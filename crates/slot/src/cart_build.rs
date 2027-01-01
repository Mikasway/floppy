//! What a worker draws for a cart. The files it reads may change or be broken: it always
//! gives a face, so the worker goes on to the next cart and no seat waits for ever.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use slot_store::Cart;
use slot_ui::{
    cart_face_fitted, cart_face_with, cart_interior, case_face, case_inside, disc_case, in_case,
    label_colour, shows_interior, CartFace,
};

use crate::label_cache::{cd_print, front_art, label_art};

/// Times a label is drawn again because its picture took another shape meanwhile.
const SHAPES: usize = 3;
/// Times a cart whose drawing fails is tried before it gets a plainer face.
const TRIES: usize = 2;

/// A cart's face and, where the shelf needs it, what is inside it: for a CD case only when it is
/// about to open (`opens`), and it always gives something then, or it would be asked for ever.
pub fn build(root: &Path, cart: &Cart, opens: bool) -> (CartFace, Option<CartFace>) {
    slot_store::header_index::verify(&cart.rom);
    let face = face(root, cart);
    let cased = in_case(cart.platform);
    let interior = caught(|| {
        #[cfg(test)]
        tests::fails("inside");
        match cased {
            true => opens.then(|| case_inside(cart, &face, cd_print(root, cart))),
            false => shows_interior(cart).then(|| cart_interior(cart)),
        }
    });
    let interior = interior.flatten().or_else(|| (cased && opens).then(|| plain(cart)));
    (face, interior)
}

/// A cart's face: with its label, else without, else in one colour.
pub fn face(root: &Path, cart: &Cart) -> CartFace {
    (0..TRIES)
        .find_map(|_| caught(|| labelled_face(root, cart)))
        .or_else(|| {
            caught(|| {
                #[cfg(test)]
                tests::fails("unlabelled");
                match disc_case(cart.platform) {
                    true => case_face(cart, None),
                    false => cart_face_with(&unlabelled(cart), None),
                }
            })
        })
        .unwrap_or_else(|| plain(cart))
}

/// The face of a cart with its label, drawn again when the label takes another shape meanwhile.
fn labelled_face(root: &Path, cart: &Cart) -> CartFace {
    if disc_case(cart.platform) {
        return case_face(cart, front_art(root, cart));
    }
    for _ in 0..SHAPES {
        let art = label_art(root, cart);
        #[cfg(test)]
        crate::cart_workers_tests::meanwhile(cart);
        let (face, fits) = cart_face_fitted(cart, art);
        if fits {
            return face;
        }
    }
    cart_face_with(cart, None)
}

/// `None` when `draw` panicked: the reason is already on stderr.
pub(crate) fn caught<T>(draw: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(draw)).ok()
}

fn unlabelled(cart: &Cart) -> Cart {
    Cart {
        label: None,
        ..cart.clone()
    }
}

/// One colour, as the shelf shows a cart whose face is not there yet.
fn plain(cart: &Cart) -> CartFace {
    let [r, g, b] = label_colour(&cart.stem);
    CartFace {
        rgba: vec![r, g, b, 255],
        w: 1,
        h: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart_workers_tests::{cart, during, png_of, replaced_once};
    use crate::face_builder::FaceBuilder;
    use slot_store::Platform;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    thread_local! {
        static FAILS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    pub(super) fn fails(step: &str) {
        assert!(!FAILS.with_borrow(|f| f.contains(&step)), "{step} fails");
    }

    const US: (u32, u32) = (600, 257);
    const PAL: (u32, u32) = (600, 209);

    #[test]
    fn a_label_replaced_while_it_is_drawn_is_drawn_again_in_its_new_shape() {
        for (old, new) in [(US, PAL), (PAL, US)] {
            let d = tempfile::tempdir().unwrap();
            let c = cart(d.path(), Platform::Snes, 0, Some(old));
            replaced_once(&c, new);
            let face = build(d.path(), &c, true).0;
            let there = tempfile::tempdir().unwrap();
            let c = cart(there.path(), Platform::Snes, 0, Some(new));
            assert!(
                face.rgba == build(there.path(), &c, true).0.rgba,
                "{old:?} to {new:?}"
            );
        }
    }

    /// The label changes shape during every try: after the last one the cart keeps the face it
    /// has without a picture, rather than being drawn for ever.
    #[test]
    fn a_label_whose_shape_never_settles_leaves_the_face_without_it() {
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), Platform::Snes, 0, Some(US));
        let label = c.label.clone().unwrap();
        let turns = Arc::new(AtomicUsize::new(0));
        let n = turns.clone();
        during(&c, move || {
            let turn = n.fetch_add(1, Ordering::SeqCst);
            let size = if turn.is_multiple_of(2) { PAL } else { US };
            crate::art::make::write_replacing(&label, &png_of(size)).unwrap();
        });
        let face = build(d.path(), &c, true).0;
        assert_eq!(turns.load(Ordering::SeqCst), 3);
        assert!(face.rgba == cart_face_with(&c, None).rgba);
    }

    #[test]
    fn a_cart_whose_label_cannot_be_drawn_gets_the_face_it_has_without_one() {
        let d = tempfile::tempdir().unwrap();
        let bare = cart(d.path(), Platform::Snes, 0, None);
        for size in [US, PAL] {
            let c = cart(d.path(), Platform::Snes, 0, Some(size));
            during(&c, || panic!("this label cannot be drawn"));
            let face = build(d.path(), &c, true).0;
            assert!(face.rgba == cart_face_with(&bare, None).rgba, "{size:?}");
        }
    }

    #[test]
    fn a_drawing_that_fails_once_is_tried_again() {
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), Platform::Snes, 0, Some(US));
        let tries = AtomicUsize::new(0);
        during(&c, move || {
            assert!(tries.fetch_add(1, Ordering::SeqCst) > 0, "once")
        });
        let face = build(d.path(), &c, true).0;
        assert!(face.rgba == cart_face_with(&c, label_art(d.path(), &c)).rgba);
    }

    #[test]
    fn a_cart_nothing_can_be_drawn_for_gets_one_solid_pixel() {
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), Platform::Gba, 0, None);
        during(&c, || panic!("this cart cannot be drawn"));
        FAILS.set(vec!["unlabelled", "inside"]);
        let (face, inside) = build(d.path(), &c, true);
        assert_eq!(
            (face.w, face.h, face.rgba.len(), face.rgba[3]),
            (1, 1, 4, 255)
        );
        assert!(inside.is_none());
    }

    #[test]
    fn a_cart_whose_inside_cannot_be_drawn_keeps_its_face() {
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), Platform::Port, 0, None);
        let (whole, inside) = build(d.path(), &c, true);
        assert!(inside.unwrap().w > 1);
        assert!(build(d.path(), &c, false).1.is_none(), "what a case holds is only for one that opens");
        FAILS.set(vec!["inside"]);
        let (face, inside) = build(d.path(), &c, true);
        assert!(face.rgba == whole.rgba);
        assert_eq!(inside.unwrap().w, 1, "one colour, not asked for again");
    }

    fn lid(builder: &FaceBuilder, cart: &Cart) -> CartFace {
        builder.request(cart.clone());
        let from = std::time::Instant::now();
        loop {
            if let Some(built) = builder.take() {
                return built.lid;
            }
            assert!(from.elapsed().as_secs() < 30, "no lid for {}", cart.stem);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// The `png` crate itself panics on this one.
    #[test]
    fn a_picture_whose_palette_is_cut_short_stops_no_worker() {
        let d = tempfile::tempdir().unwrap();
        let mut png = Vec::new();
        let mut e = png::Encoder::new(&mut png, 8, 8);
        e.set_color(png::ColorType::Indexed);
        e.set_depth(png::BitDepth::Eight);
        e.set_palette(vec![1, 2]);
        e.write_header()
            .unwrap()
            .write_image_data(&[0; 64])
            .unwrap();
        let c = cart(d.path(), Platform::Gba, 0, Some((8, 8)));
        std::fs::write(c.label.as_ref().unwrap(), png).unwrap();
        let bare = cart_face_with(&unlabelled(&c), None);
        assert!(build(d.path(), &c, true).0.rgba == bare.rgba);
        let builder = FaceBuilder::spawn(d.path().to_path_buf());
        for c in [c, cart(d.path(), Platform::Gba, 1, None)] {
            let bare = cart_face_with(&unlabelled(&c), None);
            assert!(lid(&builder, &c).rgba == slot_ui::padded(&bare, slot_ui::TURN_PAD).rgba);
        }
    }

    #[test]
    fn a_game_replaced_since_its_code_was_read_is_read_again() {
        use slot_store::header_index::{gba_code, peek_gba_code};
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), Platform::Snes, 0, None);
        std::fs::write(&c.rom, [0; 200]).unwrap();
        gba_code(&c.rom);
        std::fs::write(&c.rom, [0; 300]).unwrap();
        build(d.path(), &c, true);
        assert_eq!(peek_gba_code(&c.rom), None);
    }

    #[test]
    fn the_open_cart_is_drawn_again_too_when_its_label_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), Platform::Snes, 0, Some(US));
        replaced_once(&c, PAL);
        let builder = FaceBuilder::spawn(d.path().to_path_buf());
        let lid = lid(&builder, &c);
        let there = tempfile::tempdir().unwrap();
        let new = cart(there.path(), Platform::Snes, 0, Some(PAL));
        let want = cart_face_with(&new, label_art(there.path(), &new));
        assert!(lid.rgba == slot_ui::padded(&want, slot_ui::TURN_PAD).rgba);
    }
}
