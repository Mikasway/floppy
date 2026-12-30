//! A label written again at the same path can give a cart another mould. Its old picture stays up
//! until the new one lands: where it was, not where the new mould would put it.

use std::path::Path;

use slot_store::{Cart, Platform};
use slot_ui::{
    draw_shelf_grid, draw_shelf_list, forget_label_dims, home_mould_of, Canvas, Draw, HomeMould, Shelf,
    ShelfListFaces, SlotChrome, TexId,
};

fn write_label(path: &Path, w: u32, h: u32) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(&vec![200u8; (w * h * 4) as usize]).unwrap();
    drop(writer);
    forget_label_dims(path);
}

fn place(out: &[Draw], face: TexId) -> [f32; 4] {
    out.iter()
        .find_map(|d| match *d {
            Draw::Tex { x, y, w, h, tex, .. } if tex == face => Some([x, y, w, h]),
            _ => None,
        })
        .expect("the picture is not drawn")
}

/// Where the grid, the list, then the slot put the picture.
fn places(shelf: &Shelf, face: TexId) -> [[f32; 4]; 3] {
    let (mut grid, mut list, mut slot) = (Vec::new(), Vec::new(), Vec::new());
    draw_shelf_grid(Canvas::FRAMED, shelf, 0.0, &|_| false, &mut grid);
    draw_shelf_list(Canvas::FRAMED, &ShelfListFaces::default(), shelf, None, 0.0, None, &mut list);
    let cart = &shelf.carts[0];
    SlotChrome {
        cart,
        face: Some(face),
        rest: 0.0,
        scale: 1.0,
        seat: 1.0,
        alert: None,
        dim: 0.0,
        screen: 0.0,
        game: false,
        over: true,
        behind: [None, None],
        slot: None,
        canvas: Canvas::FRAMED,
    }
    .draw_as(shelf.mould_of(&cart.stem), &mut slot);
    [place(&grid, face), place(&list, face), place(&slot, face)]
}

#[test]
fn a_label_written_again_does_not_move_the_old_picture() {
    let dir = tempfile::tempdir().unwrap();
    let label = dir.path().join("label.png");
    write_label(&label, 365, 600);
    let cart = Cart {
        platform: Platform::Nes,
        stem: "Super Mario Bros. (USA)".into(),
        rom: "Games/NES/Super Mario Bros. (USA).nes".into(),
        label: Some(label.clone()),
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    };
    assert_eq!(home_mould_of(&cart), Some(HomeMould::Nes));
    let (old, new) = (TexId::from_raw(7), TexId::from_raw(8));
    let mut shelf = Shelf::new(vec![cart.clone()]);
    shelf.set_face(0, old);
    let before = places(&shelf, old);

    write_label(&label, 600, 288);
    assert_eq!(home_mould_of(&cart), Some(HomeMould::Famicom));
    shelf.outdate_face(0);
    assert!(shelf.wants_face(0));
    assert_eq!(places(&shelf, old), before, "the old picture moved");

    assert_eq!(shelf.set_face(0, new), Some(old));
    let after = places(&shelf, new);
    assert!((0..3).all(|i| after[i] != before[i]), "the new picture sits in the old mould");
}
