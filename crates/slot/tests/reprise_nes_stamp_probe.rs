#[test]
fn same_stamp_bulk_replacement_redraws() {
    fn png(rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 4, 4);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgb.repeat(16)).unwrap();
        writer.finish().unwrap();
        out
    }

    let root = tempfile::tempdir().unwrap();
    let label = root.path().join("Labels/NES/Zelda.png");
    std::fs::create_dir_all(label.parent().unwrap()).unwrap();
    let cart = slot_store::Cart {
        platform: slot_store::Platform::Nes,
        stem: "Zelda".into(),
        rom: root.path().join("Games/NES/Zelda.nes"),
        label: Some(label.clone()),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    let old = png([200, 10, 10]);
    let new = png([10, 10, 200]);
    assert_eq!(old.len(), new.len());
    std::fs::write(&label, old).unwrap();
    let modified = std::fs::metadata(&label).unwrap().modified().unwrap();
    slot::label_cache::learn_stamps(root.path());
    let before = slot::label_cache::label_art(root.path(), &cart).unwrap();
    slot::art::make::write_replacing(&label, &new).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&label)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(std::fs::read(&label).unwrap(), new);
    let after = slot::label_cache::label_art(root.path(), &cart).unwrap();
    assert!(before != after, "cached red label was served after equal-stamp blue replacement");
}
