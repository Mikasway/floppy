//! Mockup generator for Super Nintendo labels shown whole: for every picture in
//! `$LABEL_WHOLE_INPUTS` (`<name>.png`, its game's name after the first `--`), writes the face the
//! shelf draws (its label through the label cache) and the studio's real-label face, under
//! `$SCRATCH_PNG_DIR/<name>/shelf-<tag>.png` and `studio-<tag>.png`, `<tag>` being
//! `$LABEL_WHOLE_TAG`. Does nothing without SCRATCH_PNG_DIR.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::CartFace;

fn write(path: &Path, f: &CartFace) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), f.w, f.h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&f.rgba).unwrap();
}

#[test]
fn shots() {
    let (Ok(out), Ok(inputs)) = (
        std::env::var("SCRATCH_PNG_DIR"),
        std::env::var("LABEL_WHOLE_INPUTS"),
    ) else {
        return;
    };
    let tag = std::env::var("LABEL_WHOLE_TAG").unwrap_or_else(|_| "shot".into());
    for entry in std::fs::read_dir(&inputs).unwrap().flatten() {
        // A card of its own: two pictures for one game must not share a label's path (its size
        // is kept a few seconds).
        let root = tempfile::tempdir().unwrap();
        let path = entry.path();
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let stem = name.split_once("--").map_or(name.as_str(), |(_, s)| s).to_string();
        let label = root.path().join("Labels/SNES").join(format!("{stem}.png"));
        std::fs::create_dir_all(label.parent().unwrap()).unwrap();
        std::fs::copy(&path, &label).unwrap();
        let cart = Cart {
            platform: Platform::Snes,
            stem: stem.clone(),
            rom: root.path().join(format!("Games/SNES/{stem}.sfc")),
            label: Some(label.clone()),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let art = slot::label_cache::label_art(root.path(), &cart);
        let shelf = slot_ui::cart_face_with(&cart, art);
        write(&Path::new(&out).join(&name).join(format!("shelf-{tag}.png")), &shelf);
        // The studio draws its faces without the cart's label (`App::studio_preview`).
        let job = slot::studio_faces::PreviewJob {
            session: 1,
            gen: 0,
            cart: Cart {
                label: None,
                ..cart.clone()
            },
            ground: None,
            text: false,
            marker: false,
            real: Some(label.clone()),
            logo: None,
            wheel: None,
            existing: Some(label.clone()),
            look: None,
        };
        let faces = slot::studio_faces::build(job, &mut Default::default());
        let real = faces
            .faces
            .iter()
            .find(|(k, _)| *k == slot::studio::LabelKind::Real)
            .map(|(_, f)| f)
            .expect("no real-label face");
        write(&Path::new(&out).join(&name).join(format!("studio-{tag}.png")), real);
    }
}
