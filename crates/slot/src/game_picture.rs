//! The picture of a game handed over to PPSSPP: its menu shows the game seated in Floppy's slot.

use std::path::Path;

use slot_store::Cart;

/// psp.sh looks for it there.
const NAME: &str = "slot-game.png";

/// Leaves the game's face in `run`. Without it the menu's slot is empty: nothing is held up.
pub fn leave(run: &Path, root: &Path, cart: &Cart) {
    let to = run.join(NAME);
    let _ = std::fs::remove_file(&to);
    let face = crate::cart_build::face(root, cart);
    let left = encode(&face).map_err(std::io::Error::other)
        .and_then(|png| crate::loading_mark::write_new(&to, png));
    if let Err(e) = left {
        eprintln!("slot: psp: no picture of the game for its menu: {e}");
    }
}

fn encode(face: &slot_ui::CartFace) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, face.w, face.h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()?.write_image_data(&face.rgba)?;
    Ok(out)
}
