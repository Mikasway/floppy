use std::path::Path;

use slot::label_cache::{
    cache_path, cd_path, cd_print, fresh, front_art, front_path, label_art, learn_stamps, relearn_stamps, stale, Rebuild, SCREEN_FROM,
};
use slot_store::{Cart, Platform};
use slot_ui::label_size;

fn label_png(path: &Path, w: u32, h: u32, rgb: [u8; 3]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgb);
    let mut writer = enc.write_header().unwrap();
    let px: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    writer.write_image_data(&px).unwrap();
}

fn cart_with_label(root: &Path, rgb: [u8; 3]) -> Cart {
    let label = root.join("Labels/GBA/Emerald.png");
    label_png(&label, 640, 330, rgb);
    Cart {
        platform: Platform::Gba,
        stem: "Emerald".into(),
        rom: root.join("Games/GBA/Emerald.gba"),
        label: Some(label),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

#[test]
fn a_scaled_label_is_cached_outside_the_studio_folder_and_read_back() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    let first = label_art(d.path(), &cart).expect("no art from a good label");
    let cached = cache_path(d.path(), &cart);
    assert!(cached.starts_with(d.path().join("Cache/Labels")));
    assert!(cached.is_file(), "the scaled label was not cached");
    let (w, h) = label_size(&cart);
    assert_eq!(first.len(), (w * h * 4) as usize);
    assert_eq!(label_art(d.path(), &cart), Some(first));
}

#[test]
fn a_redrawn_label_replaces_its_cached_copy() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    let red = label_art(d.path(), &cart).unwrap();
    label_png(cart.label.as_ref().unwrap(), 600, 330, [10, 10, 200]);
    let blue = label_art(d.path(), &cart).unwrap();
    assert_ne!(red, blue, "the old label came back from the cache");
    assert_eq!(&blue[..3], &[10, 10, 200]);
}

#[test]
fn a_truncated_cache_file_is_rebuilt() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    let good = label_art(d.path(), &cart).unwrap();
    let cached = cache_path(d.path(), &cart);
    let bytes = std::fs::read(&cached).unwrap();
    std::fs::write(&cached, &bytes[..bytes.len() / 2]).unwrap();
    assert!(
        !fresh(d.path(), &cart),
        "a cut-off cache file counted as fresh"
    );
    assert_eq!(label_art(d.path(), &cart), Some(good));
    assert_eq!(std::fs::read(&cached).unwrap(), bytes);
}

#[test]
fn a_label_that_will_not_decode_is_remembered_so_it_is_not_rebuilt_every_boot() {
    let d = tempfile::tempdir().unwrap();
    let mut cart = cart_with_label(d.path(), [200, 10, 10]);
    let bad = d.path().join("Labels/GBA/Broken.png");
    std::fs::write(&bad, b"not a png").unwrap();
    cart.label = Some(bad);
    assert!(!fresh(d.path(), &cart));
    assert_eq!(label_art(d.path(), &cart), None);
    assert!(
        fresh(d.path(), &cart),
        "a bad label stays stale and rebuilds forever"
    );
    assert_eq!(label_art(d.path(), &cart), None);
}

#[test]
fn a_rebuild_caches_every_stale_label_and_counts_to_the_end() {
    let d = tempfile::tempdir().unwrap();
    let carts: Vec<Cart> = (0..6)
        .map(|i| {
            let mut c = cart_with_label(d.path(), [i * 40, 10, 10]);
            c.stem = format!("Cart {i}");
            let label = d.path().join(format!("Labels/GBA/{}.png", c.stem));
            std::fs::rename(c.label.as_ref().unwrap(), &label).unwrap();
            c.label = Some(label);
            c
        })
        .collect();
    let todo = stale(d.path(), carts.iter());
    assert_eq!(todo.len(), 6);
    let rebuild = Rebuild::start(d.path(), todo);
    let began = std::time::Instant::now();
    while !rebuild.finished() {
        assert!(began.elapsed().as_secs() < 30, "the rebuild never finished");
        std::thread::yield_now();
    }
    assert_eq!((rebuild.done(), rebuild.total()), (6, 6));
    assert!(stale(d.path(), carts.iter()).is_empty());
}

// a_rebuild_that_stops_moving_lets_the_shelf_come_up lives in label_cache.rs: it holds the
// rebuild through a test-only gate, which only the library's own tests can reach.

#[test]
fn a_rebuild_that_keeps_moving_is_not_stalled() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [10, 10, 10]);
    let mut rebuild =
        Rebuild::start_with_stall(d.path(), vec![cart], std::time::Duration::from_secs(5));
    let began = std::time::Instant::now();
    while !rebuild.finished() {
        assert!(began.elapsed().as_secs() < 30, "the rebuild never finished");
        assert!(!rebuild.stalled());
        std::thread::yield_now();
    }
}

#[test]
fn ensure_moves_an_existing_system_cache_to_the_root() {
    let d = tempfile::tempdir().unwrap();
    let old = d.path().join("System/Cache/Labels/GBA/x.bin");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, b"art").unwrap();
    slot::root::ensure(d.path());
    assert_eq!(
        std::fs::read(d.path().join("Cache/Labels/GBA/x.bin")).unwrap(),
        b"art"
    );
    assert!(!d.path().join("System/Cache").exists());
}

#[test]
fn ensure_drops_the_old_cache_when_the_new_one_exists() {
    let d = tempfile::tempdir().unwrap();
    let old = d.path().join("System/Cache/Labels/GBA/old.bin");
    let new = d.path().join("Cache/Labels/GBA/new.bin");
    for p in [&old, &new] {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"art").unwrap();
    }
    slot::root::ensure(d.path());
    assert!(new.is_file());
    assert!(!d.path().join("Cache/Labels/GBA/old.bin").exists());
    assert!(!d.path().join("System/Cache").exists());
}

#[test]
fn only_a_big_rebuild_takes_the_screen() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [10, 10, 10]);
    let batch = |n: usize| Rebuild::start(d.path(), vec![cart.clone(); n]);
    assert!(!batch(SCREEN_FROM - 1).on_screen());
    assert!(batch(SCREEN_FROM).on_screen());
}

#[test]
fn the_cache_holds_compressed_rgb_and_reads_back_opaque() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    let art = label_art(d.path(), &cart).unwrap();
    let (w, h) = label_size(&cart);
    assert_eq!(art.len(), (w * h * 4) as usize);
    assert!(
        art.chunks_exact(4).all(|p| p == [200, 10, 10, 255]),
        "the label came back changed"
    );
    let size = std::fs::metadata(cache_path(d.path(), &cart))
        .unwrap()
        .len();
    assert!(
        size < u64::from(w * h),
        "a flat label cached at {size} bytes for {w}x{h}"
    );
    assert_eq!(label_art(d.path(), &cart), Some(art));
}

#[test]
fn an_old_raw_cache_file_is_rebuilt_and_removed() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    let old = d.path().join("Cache/Labels/GBA/Emerald.rgba");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, vec![0u8; 4096]).unwrap();
    assert_eq!(
        stale(d.path(), [&cart].into_iter()).len(),
        1,
        "an old raw cache counted as current"
    );
    assert!(label_art(d.path(), &cart).is_some());
    assert!(!old.exists(), "the old raw cache file was left behind");
    assert!(stale(d.path(), [&cart].into_iter()).is_empty());
}

#[test]
fn a_label_changed_between_boots_is_redrawn_from_the_learned_stamps() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    label_art(d.path(), &cart).unwrap();
    label_png(cart.label.as_ref().unwrap(), 600, 330, [10, 10, 200]);
    learn_stamps(d.path());
    assert_eq!(&label_art(d.path(), &cart).unwrap()[..3], &[10, 10, 200]);
}

#[test]
fn a_label_changed_after_a_rescan_is_redrawn() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    learn_stamps(d.path());
    label_art(d.path(), &cart).unwrap();
    label_png(cart.label.as_ref().unwrap(), 600, 330, [10, 10, 200]);
    relearn_stamps(d.path());
    assert_eq!(&label_art(d.path(), &cart).unwrap()[..3], &[10, 10, 200]);
}

#[test]
fn a_label_changed_again_after_the_refresh_lands_is_redrawn() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    learn_stamps(d.path());
    label_art(d.path(), &cart).unwrap();
    label_png(cart.label.as_ref().unwrap(), 600, 330, [10, 10, 200]);
    relearn_stamps(d.path()).unwrap().join().unwrap();
    assert_eq!(&label_art(d.path(), &cart).unwrap()[..3], &[10, 10, 200]);
}

fn old_cache(root: &Path, cart: &Cart, rgb: [u8; 3]) -> std::path::PathBuf {
    let src = cart.label.as_ref().unwrap();
    let meta = std::fs::metadata(src).unwrap();
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let (w, h) = label_size(cart);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&meta.len().to_le_bytes());
    bytes.extend_from_slice(&mtime.to_le_bytes());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    for _ in 0..w * h {
        bytes.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let path = root.join("Cache/Labels/GBA/Emerald.rgba");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn an_old_raw_cache_is_block_averaged_and_drawn_again() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [200, 10, 10]);
    let old = old_cache(d.path(), &cart, [10, 10, 200]);
    assert_eq!(&label_art(d.path(), &cart).unwrap()[..3], &[200, 10, 10]);
    assert!(!old.exists(), "the old cache was left behind");
}

/// Every cartridge's label was block-averaged before, on the form the player chose too.
#[test]
fn a_cartridge_label_cached_block_averaged_is_redrawn_once_and_the_picture_stays() {
    for platform in Platform::ALL {
        if slot_ui::in_case(platform) || slot_ui::disc_case(platform) || platform == Platform::Psp {
            continue;
        }
        let d = tempfile::tempdir().unwrap();
        let mut cart = cart_with_label(d.path(), [30, 60, 200]);
        cart.platform = platform;
        let label = cart.label.clone().unwrap();
        let picture = std::fs::read(&label).unwrap();
        let old = d.path().join("Cache/Labels").join(platform.dir_name()).join("Emerald.lz4");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, block_averaged_cache(&cart, [1, 2, 3])).unwrap();
        assert_eq!(stale(d.path(), [&cart].into_iter()).len(), 1, "{platform:?}: not made again at boot");
        assert_eq!(&label_art(d.path(), &cart).unwrap()[..3], &[30, 60, 200], "{platform:?}");
        assert!(cache_path(d.path(), &cart).exists() && !old.exists(), "{platform:?}");
        assert!(stale(d.path(), [&cart].into_iter()).is_empty(), "{platform:?}: made again at each boot");
        assert_eq!(std::fs::read(&label).unwrap(), picture, "{platform:?}: the player's picture changed");
    }
}

#[test]
fn a_ps1_disc_cached_block_averaged_is_redrawn_with_lanczos_once() {
    let d = tempfile::tempdir().unwrap();
    let mut cart = cart_with_label(d.path(), [30, 60, 200]);
    cart.platform = Platform::Ps1;
    cart.stem = "Disc".into();
    let new = cache_path(d.path(), &cart);
    let old = d.path().join("Cache/Labels/PS1/Disc.lz4");
    assert_ne!(new, old);
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, block_averaged_cache(&cart, [1, 2, 3])).unwrap();
    let art = label_art(d.path(), &cart).unwrap();
    assert!(
        art.chunks_exact(4).all(|p| p != [1, 2, 3, 255]),
        "the block-averaged cache was read back"
    );
    assert!(
        new.exists() && !old.exists(),
        "the block-averaged cache was left behind"
    );
}

/// A front cached with the thin dark band it used to have is drawn again, and the old one goes.
#[test]
fn a_front_cached_before_it_filled_its_case_is_redrawn_once() {
    let d = tempfile::tempdir().unwrap();
    let mut cart = cart_with_label(d.path(), [30, 60, 200]);
    (cart.platform, cart.stem) = (Platform::Ps1, "Disc".into());
    label_png(&d.path().join("Boxes/PS1/Disc.front.png"), 496, 512, [200, 10, 10]);
    let red = front_art(d.path(), &cart).unwrap();
    assert!(red.chunks_exact(4).all(|p| p == [200, 10, 10, 255]), "a band is left");
    let new = front_path(d.path(), &cart);
    let old = d.path().join("Cache/Labels/PS1/Front/Disc.lz4");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::rename(&new, &old).unwrap();
    assert!(!fresh(d.path(), &cart), "the old one was taken for the new one");
    assert!(front_art(d.path(), &cart).is_some());
    assert!(new.exists() && !old.exists());
}

/// The shelf shows a disc console's game by its box's front, not by its disc's picture.
#[test]
fn a_disc_game_is_made_ready_by_its_front() {
    let d = tempfile::tempdir().unwrap();
    let mut cart = cart_with_label(d.path(), [30, 60, 200]);
    cart.platform = Platform::Ps1;
    cart.stem = "Disc".into();
    let waiting = |cart: &Cart| stale(d.path(), [cart].into_iter()).len();
    assert_eq!((waiting(&cart), fresh(d.path(), &cart)), (0, true), "no front: nothing to make");
    let front = d.path().join("Boxes/PS1/Disc.front.png");
    std::fs::create_dir_all(front.parent().unwrap()).unwrap();
    label_png(&front, 600, 600, [200, 10, 10]);
    assert_eq!((waiting(&cart), fresh(d.path(), &cart)), (1, false));
    let mut rebuild = Rebuild::start(d.path(), vec![cart.clone()]);
    while !rebuild.finished() {
        assert!(!rebuild.stalled());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!((waiting(&cart), fresh(d.path(), &cart)), (0, true));
    label_png(&front, 600, 580, [10, 200, 10]);
    assert!(!fresh(d.path(), &cart), "a front the player replaced is drawn again");
}

#[test]
fn a_ps1_disc_cache_is_never_taken_for_another_disc_block_averaged_one() {
    let d = tempfile::tempdir().unwrap();
    let mut x = cart_with_label(d.path(), [30, 60, 200]);
    x.platform = Platform::Ps1;
    x.stem = "X".into();
    let mut x_l3 = x.clone();
    x_l3.stem = "X.l3".into();
    assert!(label_art(d.path(), &x).is_some());
    let kept = cache_path(d.path(), &x);
    assert_ne!(kept, d.path().join("Cache/Labels/PS1/X.l3.lz4"));
    assert!(label_art(d.path(), &x_l3).is_some());
    assert!(kept.exists(), "redrawing one disc deleted another's cache");
}

#[test]
fn a_cache_drawn_before_super_nintendo_labels_kept_their_top_is_redrawn() {
    let d = tempfile::tempdir().unwrap();
    let cart = cart_with_label(d.path(), [30, 60, 200]);
    let cached = cache_path(d.path(), &cart);
    std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
    let mut old = block_averaged_cache(&cart, [1, 2, 3]);
    old[..4].copy_from_slice(b"SLC2");
    std::fs::write(&cached, &old).unwrap();
    assert!(!fresh(d.path(), &cart), "an SLC2 cache counted as fresh");
    let art = label_art(d.path(), &cart).unwrap();
    assert_eq!(&art[..3], &[30, 60, 200], "the SLC2 cache was read back");
    assert!(fresh(d.path(), &cart), "the label was not cached again");
}

/// A cache in the current format, for the label as it stands, holding one colour.
fn block_averaged_cache(cart: &Cart, rgb: [u8; 3]) -> Vec<u8> {
    let meta = std::fs::metadata(cart.label.as_ref().unwrap()).unwrap();
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let (w, h) = label_size(cart);
    let px: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    let body = lz4_flex::block::compress(&px);
    let mut bytes = b"SLC3".to_vec();
    bytes.extend_from_slice(&meta.len().to_le_bytes());
    bytes.extend_from_slice(&mtime.to_le_bytes());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&body);
    bytes
}

#[test]
fn a_label_replaced_at_the_same_date_and_size_is_drawn_again() {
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
    assert!(
        before != after,
        "cached red label was served after equal-stamp blue replacement"
    );
}

/// A PSP game's disc scan, cut out: an opaque disc on a see-through square.
fn cut_out_disc_png(path: &Path, side: u32) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(file, side, side);
    enc.set_color(png::ColorType::Rgba);
    let mut writer = enc.write_header().unwrap();
    let r = side as f32 / 2.0;
    let px: Vec<u8> = (0..side * side)
        .flat_map(|i| {
            let (x, y) = ((i % side) as f32 + 0.5 - r, (i / side) as f32 + 0.5 - r);
            let a = if x.hypot(y) <= r - 1.0 { 255 } else { 0 };
            [(i % 251) as u8, 90, (i % 199) as u8, a]
        })
        .collect();
    writer.write_image_data(&px).unwrap();
}

#[test]
fn a_cut_out_psp_disc_is_served_from_the_cache_without_decoding_it_again() {
    let d = tempfile::tempdir().unwrap();
    let label = d.path().join("Labels/PSP/Daxter.png");
    cut_out_disc_png(&label, 400);
    let cart = Cart {
        platform: Platform::Psp,
        stem: "Daxter".into(),
        rom: d.path().join("Games/PSP/Daxter.iso"),
        label: Some(label.clone()),
        title: "Daxter".into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    let first = label_art(d.path(), &cart).expect("no art from a cut-out disc");
    assert_eq!(
        first.len(),
        (slot_ui::UMD_W * slot_ui::UMD_H * 4) as usize,
        "a cut-out disc is the UMD's whole face"
    );
    // Same length, same date, no longer a picture: only the cache can answer now.
    let modified = std::fs::metadata(&label).unwrap().modified().unwrap();
    let len = std::fs::metadata(&label).unwrap().len() as usize;
    std::fs::write(&label, vec![0u8; len]).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&label)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let again = label_art(d.path(), &cart);
    assert!(
        again.as_ref() == Some(&first),
        "the disc was decoded again instead of read from the cache (got {:?} bytes)",
        again.as_ref().map(Vec::len)
    );
}

fn psp_cart(root: &Path, label: &Path) -> Cart {
    let stem = label.file_stem().unwrap().to_string_lossy().into_owned();
    Cart {
        platform: Platform::Psp,
        rom: root.join(format!("Games/PSP/{stem}.iso")),
        stem,
        label: Some(label.to_path_buf()),
        title: "Daxter".into(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    }
}

/// The label's length and date in seconds, as the cache dates it.
fn cache_stamp(path: &Path) -> (u64, u64) {
    let meta = std::fs::metadata(path).unwrap();
    let secs = meta
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    (meta.len(), secs)
}

/// Same length, same date, no longer a picture: only the cache can answer now.
fn blank_keeping_stamp(path: &Path) {
    let modified = std::fs::metadata(path).unwrap().modified().unwrap();
    let len = std::fs::metadata(path).unwrap().len() as usize;
    std::fs::write(path, vec![0u8; len]).unwrap();
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
}

#[test]
fn a_cut_out_disc_cached_as_a_label_before_is_never_read_and_goes() {
    let d = tempfile::tempdir().unwrap();
    let label = d.path().join("Labels/PSP/Daxter.png");
    cut_out_disc_png(&label, 400);
    let cart = psp_cart(d.path(), &label);
    let (w, h) = label_size(&cart);
    let truth = slot_ui::label_art_from(&cart, &label, w, h).unwrap();
    // What the cache wrote before, where it wrote it: the label's size in the head, the whole
    // face's RGB after it. It never read back, and it would come back opaque if it did.
    let rgb: Vec<u8> = truth
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let body = lz4_flex::block::compress(&rgb);
    let (len, secs) = cache_stamp(&label);
    let mut old = b"SLC3".to_vec();
    old.extend_from_slice(&len.to_le_bytes());
    old.extend_from_slice(&secs.to_le_bytes());
    old.extend_from_slice(&w.to_le_bytes());
    old.extend_from_slice(&h.to_le_bytes());
    old.extend_from_slice(&(body.len() as u32).to_le_bytes());
    old.extend_from_slice(&body);
    let old_path = d.path().join("Cache/Labels/PSP/Daxter.lz4");
    std::fs::create_dir_all(old_path.parent().unwrap()).unwrap();
    std::fs::write(&old_path, old).unwrap();
    assert_eq!(
        stale(d.path(), [&cart].into_iter()),
        vec![cart.clone()],
        "the old cache counts as the disc's: it is not cached again at boot"
    );
    assert_eq!(label_art(d.path(), &cart), Some(truth.clone()));
    assert!(!old_path.exists(), "the old cache stays on the card");
    blank_keeping_stamp(&label);
    assert_eq!(
        label_art(d.path(), &cart),
        Some(truth),
        "the disc was not cached whole"
    );
}

#[test]
fn a_psp_title_screen_is_still_cached_at_the_label_size() {
    let d = tempfile::tempdir().unwrap();
    let label = d.path().join("Labels/PSP/Daxter.png");
    label_png(&label, 480, 272, [30, 140, 220]);
    let cart = psp_cart(d.path(), &label);
    let (w, h) = label_size(&cart);
    let first = label_art(d.path(), &cart).unwrap();
    assert_eq!(first.len(), (w * h * 4) as usize);
    blank_keeping_stamp(&label);
    assert_eq!(label_art(d.path(), &cart), Some(first));
}

#[test]
fn a_psp_picture_sent_over_the_web_drops_its_cache() {
    // Its own lock group: a forgetting beside Daxter would keep Daxter's old cache.
    let d = tempfile::tempdir().unwrap();
    let label = d.path().join("Labels/PSP/Loco Roco.png");
    cut_out_disc_png(&label, 400);
    let cart = psp_cart(d.path(), &label);
    label_art(d.path(), &cart).unwrap();
    let cached = cache_path(d.path(), &cart);
    assert!(cached.is_file());
    let segs = ["Labels", "PSP", "Loco Roco.png"].map(String::from);
    assert!(slot::label_cache::forget_sent(d.path(), &segs));
    assert!(
        !cached.exists(),
        "the sent picture's old cache is still served"
    );
}

#[test]
fn a_pc_games_cd_is_printed_once_and_again_when_its_picture_changes() {
    let d = tempfile::tempdir().unwrap();
    let label = d.path().join("Labels/PORTS/Cave Story.png");
    label_png(&label, 64, 48, [200, 40, 40]);
    let cart = Cart {
        platform: Platform::Port,
        stem: "Cave Story".into(),
        rom: "Games/PORTS/Cave Story.port".into(),
        label: Some(label.clone()),
        title: String::new(),
        code: String::new(),
        shell: None,
        tags: Vec::new(),
    };
    let first = cd_print(d.path(), &cart).unwrap();
    assert_eq!(first.len(), (slot_ui::CD * slot_ui::CD * 4) as usize);
    blank_keeping_stamp(&label);
    assert_eq!(cd_print(d.path(), &cart), Some(first), "decoded again");
    let segs = ["Labels", "PORTS", "Cave Story.png"].map(String::from);
    assert!(slot::label_cache::forget_sent(d.path(), &segs));
    assert!(!cd_path(d.path(), &cart).exists(), "the sent picture's old print is still served");
}

#[test]
fn a_label_of_another_shape_sent_over_the_web_takes_its_mould_at_once() {
    // Sent under the card's own name, then under another case of it.
    for sent in ["Mario.png", "mario.PNG"] {
        let d = tempfile::tempdir().unwrap();
        let label = d.path().join("Labels").join("SNES").join("Mario.png");
        label_png(&label, 600, 257, [200, 10, 10]);
        let cart = Cart {
            platform: Platform::Snes,
            stem: "Mario".into(),
            rom: d.path().join("Mario.sfc"),
            label: Some(label.clone()),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let us = label_size(&cart);
        label_png(&label, 600, 209, [10, 10, 200]);
        let segs = ["Labels", "SNES", sent].map(String::from);
        assert!(slot::label_cache::forget_sent(d.path(), &segs));
        assert_ne!(label_size(&cart), us, "{sent}: still cut for the old label");
    }
}
