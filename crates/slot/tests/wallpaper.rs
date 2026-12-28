mod common;

use slot::app::App;
use slot::wallpaper::{pick, LoadedWallpaper, WallpaperLoader};
use slot_store::{write_slot_state, Platform, Recent, SlotState, WallpaperPick};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn write_png(dir: &Path, name: &str) {
    write_png_with_value(dir, name, 0);
}

fn write_png_with_value(dir: &Path, name: &str, value: u8) {
    let f = std::fs::File::create(dir.join(name)).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), 2, 2);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()
        .unwrap()
        .write_image_data(&[value; 12])
        .unwrap();
}

fn papers(names: &[&str]) -> (tempfile::TempDir, PathBuf) {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    for n in names {
        write_png(&dir, n);
    }
    (d, dir)
}

fn name(p: PathBuf) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

fn on_shelf(d: &tempfile::TempDir, shelf: &str) -> App {
    let (platform, stem) = match shelf {
        "gb" => (Platform::Gb, "Tetris"),
        "gbc" => (Platform::Gbc, "Crystal"),
        "gbav" => (Platform::Gbav, "Shrek"),
        _ => (Platform::Gba, "Emerald"),
    };
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wallpaper: WallpaperPick::Shelf,
            shelf: Some(shelf.into()),
            shelf_cart: Some(Recent {
                platform,
                stem: stem.into(),
            }),
            ..SlotState::default()
        },
    )
    .unwrap();
    App::boot(d.path())
}

fn all_shelves_card(names: &[&str]) -> tempfile::TempDir {
    let (d, _) = papers(names);
    common::write_gb_cart(&d, "Tetris", "TETRIS");
    let gbc = d.path().join("Games").join(Platform::Gbc.dir_name());
    std::fs::create_dir_all(&gbc).unwrap();
    std::fs::write(gbc.join("Crystal.gbc"), vec![0u8; 0x150]).unwrap();
    let gbav = d.path().join("Games").join(Platform::Gbav.dir_name());
    std::fs::create_dir_all(&gbav).unwrap();
    std::fs::write(gbav.join("Shrek.gba"), vec![0u8; 0x100]).unwrap();
    d
}

#[test]
fn shelf_wallpaper_follows_the_platform() {
    let d = all_shelves_card(&["GB.png", "GBC.png", "GBA.png", "GBAV.png"]);
    for (shelf, file) in [
        ("gb", "GB.png"),
        ("gbc", "GBC.png"),
        ("gba", "GBA.png"),
        ("gbav", "GBAV.png"),
    ] {
        assert_eq!(
            on_shelf(&d, shelf).shown_wallpaper().as_deref(),
            Some(file),
            "on the {shelf} shelf"
        );
    }
}

#[test]
fn shelf_wallpaper_on_gbav_falls_back_to_gba() {
    let d = all_shelves_card(&["GB.png", "GBA.png"]);
    assert_eq!(
        on_shelf(&d, "gbav").shown_wallpaper().as_deref(),
        Some("GBA.png")
    );
}

#[test]
fn shelf_wallpaper_ignores_case_and_shows_nothing_without_a_file() {
    let d = all_shelves_card(&["gbc.PNG"]);
    assert_eq!(
        on_shelf(&d, "gbc").shown_wallpaper().as_deref(),
        Some("gbc.PNG")
    );
    assert_eq!(on_shelf(&d, "gb").shown_wallpaper(), None);
}

#[test]
fn a_shelf_without_a_file_shows_default_png() {
    let d = all_shelves_card(&["GBA.png", "Default.png"]);
    assert_eq!(
        on_shelf(&d, "gb").shown_wallpaper().as_deref(),
        Some("Default.png")
    );
    assert_eq!(
        on_shelf(&d, "gbav").shown_wallpaper().as_deref(),
        Some("GBA.png")
    );
}

#[test]
fn default_png_is_listed_for_decoding() {
    let d = all_shelves_card(&["GBA.png", "default.png"]);
    assert_eq!(
        on_shelf(&d, "gba").shelf_wallpapers(),
        ["GBA.png", "default.png"]
    );
}

#[test]
fn shelf_wallpaper_changes_when_the_shelf_does() {
    let d = all_shelves_card(&["GB.png", "GBC.png", "GBA.png", "GBAV.png"]);
    let mut a = on_shelf(&d, "gba");
    let first = a.shown_wallpaper();
    a.apply(slot_input::Action::NextShelf);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    let next = a.shown_wallpaper();
    assert!(next.is_some());
    assert_ne!(first, next);
}

#[test]
fn every_shelf_wallpaper_is_listed_once_for_decoding() {
    let d = all_shelves_card(&["GB.png", "GBA.png", "Recents.png", "other.png"]);
    assert_eq!(
        on_shelf(&d, "gba").shelf_wallpapers(),
        ["GB.png", "GBA.png", "Recents.png"]
    );
}

#[test]
fn the_loader_decodes_a_wallpaper_on_its_own_thread() {
    let (d, _) = papers(&["GBA.png", "broken.png"]);
    std::fs::write(d.path().join("Wallpapers/broken.png"), b"not a png").unwrap();
    let loader = WallpaperLoader::spawn();
    loader.request(d.path(), "broken.png", (4, 4));
    loader.request(d.path(), "GBA.png", (4, 4));
    let done = take_wallpaper(&loader);
    assert_eq!(done.name, "GBA.png");
    assert_eq!(done.size, (4, 4));
    assert_eq!(done.rgba.len(), 4 * 4 * 4);
}

fn take_wallpaper(loader: &WallpaperLoader) -> LoadedWallpaper {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some(done) = loader.take() {
            return done;
        }
        assert!(std::time::Instant::now() < until, "nothing came back");
        std::thread::yield_now();
    }
}

#[test]
fn wallpapers_prefer_a_valid_variant_for_the_current_format() {
    let (card, wallpapers) = papers(&["Desk.png"]);
    let variant = wallpapers.join("Formats/4x3");
    std::fs::create_dir_all(&variant).unwrap();
    write_png_with_value(&variant, "Desk.png", 91);
    let loader = WallpaperLoader::spawn();

    loader.request(card.path(), "Desk.png", (4, 3));
    let preferred = take_wallpaper(&loader);
    assert_eq!(preferred.name, "Desk.png");
    assert_eq!(preferred.size, (4, 3));
    assert_eq!(preferred.rgba[..4], [91, 91, 91, 255]);

    loader.request(card.path(), "Desk.png", (3, 3));
    assert_eq!(take_wallpaper(&loader).rgba[..4], [0, 0, 0, 255]);

    std::fs::write(variant.join("Desk.png"), b"invalid image").unwrap();
    loader.request(card.path(), "Desk.png", (4, 3));
    assert_eq!(take_wallpaper(&loader).rgba[..4], [0, 0, 0, 255]);
}

#[test]
fn a_card_with_no_wallpapers_picks_nothing() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    assert!(pick(d.path(), 0).is_none());
    std::fs::create_dir_all(d.path().join("Wallpapers")).unwrap();
    assert!(pick(d.path(), 7).is_none(), "an empty folder picked a file");
}

#[test]
fn every_wallpaper_shows_once_before_any_repeats() {
    let (d, _) = papers(&["a.png", "b.png", "c.png", "d.png", "e.png"]);
    for round in 0..4 {
        let shown: Vec<_> = (0..5)
            .map(|i| name(pick(d.path(), (round * 5 + i) * 60).unwrap()))
            .collect();
        assert_eq!(
            shown.iter().collect::<HashSet<_>>().len(),
            5,
            "round {round} showed {shown:?}"
        );
    }
}

#[test]
fn a_new_round_never_opens_on_the_last_wallpaper() {
    let (d, _) = papers(&["a.png", "b.png", "c.png"]);
    let mut last = name(pick(d.path(), 0).unwrap());
    for seed in 1..60 {
        let next = name(pick(d.path(), seed * 60).unwrap());
        assert_ne!(next, last, "seed {seed} repeated {last}");
        last = next;
    }
}

#[test]
fn two_wallpapers_alternate() {
    let (d, _) = papers(&["psyduck.png", "aussyduck.png"]);
    let shown: Vec<_> = (0..6)
        .map(|s| name(pick(d.path(), s * 60).unwrap()))
        .collect();
    for pair in shown.windows(2) {
        assert_ne!(pair[0], pair[1], "two wallpapers gave {shown:?}");
    }
}

#[test]
fn an_added_wallpaper_joins_the_current_round() {
    let (d, dir) = papers(&["a.png", "b.png", "c.png", "d.png"]);
    let first = name(pick(d.path(), 0).unwrap());
    write_png(&dir, "new.png");
    let rest: Vec<_> = (1..5)
        .map(|s| name(pick(d.path(), s * 60).unwrap()))
        .collect();
    assert!(
        rest.contains(&"new.png".to_string()),
        "the added wallpaper missed the round: {first} then {rest:?}"
    );
    let round: HashSet<_> = std::iter::once(&first).chain(&rest).collect();
    assert_eq!(round.len(), 5, "the round repeated: {first} then {rest:?}");
}

#[test]
fn a_removed_wallpaper_is_never_picked() {
    let (d, dir) = papers(&["a.png", "b.png", "c.png"]);
    let first = name(pick(d.path(), 0).unwrap());
    let gone = ["a.png", "b.png", "c.png"]
        .into_iter()
        .find(|n| *n != first)
        .unwrap();
    std::fs::remove_file(dir.join(gone)).unwrap();
    for seed in 1..20 {
        let p = pick(d.path(), seed * 60).unwrap();
        assert!(p.exists(), "seed {seed} picked {p:?}");
        assert_ne!(name(p), gone, "seed {seed} picked the removed file");
    }
}

#[test]
fn the_shown_wallpaper_being_removed_moves_on() {
    let (d, dir) = papers(&["a.png", "b.png"]);
    let first = name(pick(d.path(), 0).unwrap());
    std::fs::remove_file(dir.join(&first)).unwrap();
    let next = name(pick(d.path(), 60).unwrap());
    assert_ne!(next, first);
    assert_eq!(name(pick(d.path(), 120).unwrap()), next, "one file left");
}

#[test]
fn a_damaged_deck_starts_a_fresh_one() {
    let (d, _) = papers(&["a.png", "b.png"]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join("Config/wallpaper.deck"), b"\xff\xfe junk").unwrap();
    assert!(pick(d.path(), 0).is_some());
}

#[test]
fn a_sidecar_is_never_the_wallpaper() {
    let (d, dir) = papers(&["psyduck.png"]);
    write_png(&dir, "._psyduck.png");
    for seed in 0..8 {
        let picked = pick(d.path(), seed).expect("a wallpaper was present");
        assert_eq!(
            picked.file_name().unwrap(),
            "psyduck.png",
            "seed {seed} picked the sidecar"
        );
    }
}

#[test]
fn only_pngs_are_picked() {
    let (d, dir) = papers(&[]);
    std::fs::write(dir.join("notes.txt"), b"hello").unwrap();
    std::fs::write(dir.join("art.jpg"), b"not a png either").unwrap();
    assert!(pick(d.path(), 0).is_none(), "a non png was picked");
    write_png(&dir, "real.PNG");
    assert!(
        pick(d.path(), 0).is_some(),
        "an upper case extension was skipped"
    );
}

/// Two collections: Golden Sun and Castlevania.
fn collection_card(names: &[&str], collection_pngs: &[&str]) -> tempfile::TempDir {
    let (d, _) = papers(names);
    let games = d.path().join("Games").join(Platform::Gba.dir_name());
    for (_, stem) in COLLECTED {
        std::fs::write(games.join(format!("{stem}.gba")), vec![0u8; 0x100]).unwrap();
    }
    let lists = d.path().join("Collections");
    std::fs::create_dir_all(&lists).unwrap();
    for name in ["Castlevania", "Golden Sun"] {
        let of = COLLECTED.iter().filter(|(c, _)| *c == name);
        let body: String = of.map(|(_, stem)| format!("gba/{stem}\n")).collect();
        std::fs::write(lists.join(format!("{name}.txt")), body).unwrap();
    }
    let art = d.path().join("Wallpapers/Collections");
    std::fs::create_dir_all(&art).unwrap();
    for n in collection_pngs {
        write_png(&art, n);
    }
    d
}

const COLLECTED: [(&str, &str); 4] = [
    ("Golden Sun", "Golden Sun (France)"),
    ("Golden Sun", "Golden Sun - L'Age Perdu (France)"),
    ("Castlevania", "Castlevania - Aria of Sorrow (Europe)"),
    ("Castlevania", "Castlevania - Harmony of Dissonance (Europe)"),
];

fn on_collection(d: &tempfile::TempDir, name: &str, wallpaper: WallpaperPick) -> App {
    let stem = COLLECTED.iter().find(|(s, _)| *s == name).unwrap().1;
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wallpaper,
            shelf: Some(format!("collection/{name}")),
            shelf_cart: Some(Recent {
                platform: Platform::Gba,
                stem: stem.into(),
            }),
            collection: Some(format!("collection/{name}")),
            ..SlotState::default()
        },
    )
    .unwrap();
    let a = App::boot(d.path());
    assert_eq!(a.shelf_platform_name(), Some(name));
    a
}

#[test]
fn a_collection_png_shows_on_its_shelf() {
    let d = collection_card(&[], &["Golden Sun.png"]);
    let mut a = on_collection(&d, "Golden Sun", WallpaperPick::Default);
    assert_eq!(
        a.shown_wallpaper().as_deref(),
        Some("Collections/Golden Sun.png")
    );
}

#[test]
fn a_collection_png_shows_even_with_wallpaper_off() {
    let d = collection_card(&[], &["Golden Sun.png"]);
    let mut a = on_collection(&d, "Golden Sun", WallpaperPick::None);
    assert_eq!(
        a.shown_wallpaper().as_deref(),
        Some("Collections/Golden Sun.png")
    );
}

#[test]
fn a_pngless_collection_shows_the_normal_wallpaper() {
    let d = collection_card(&["duck.png"], &["Golden Sun.png"]);
    let mut a = on_collection(&d, "Castlevania", WallpaperPick::File("duck.png".into()));
    assert_eq!(a.shown_wallpaper().as_deref(), Some("duck.png"));
}

#[test]
fn under_shelf_a_pngless_collection_does_not_borrow_favorites_png() {
    let d = collection_card(&["Favorites.png", "GBA.png"], &["Golden Sun.png"]);
    let mut a = on_collection(&d, "Castlevania", WallpaperPick::Shelf);
    assert_eq!(a.shown_wallpaper(), None);
}

#[test]
fn under_shelf_a_pngless_collection_shows_default_png() {
    let d = collection_card(&["Favorites.png", "Default.png"], &["Golden Sun.png"]);
    let mut a = on_collection(&d, "Castlevania", WallpaperPick::Shelf);
    assert_eq!(a.shown_wallpaper().as_deref(), Some("Default.png"));
}

#[test]
fn wallpaper_name_matches_without_regard_to_case() {
    let d = collection_card(&[], &["golden sun.PNG"]);
    let mut a = on_collection(&d, "Golden Sun", WallpaperPick::Default);
    assert_eq!(
        a.shown_wallpaper().as_deref(),
        Some("Collections/golden sun.PNG")
    );
}

#[test]
fn collection_pngs_are_preloaded() {
    let d = collection_card(&["duck.png"], &["Golden Sun.png"]);
    let a = on_collection(&d, "Castlevania", WallpaperPick::File("duck.png".into()));
    let names = a.shelf_wallpapers();
    assert!(
        names.contains(&"Collections/Golden Sun.png".to_string()),
        "{names:?}"
    );
    assert!(names.contains(&"duck.png".to_string()), "{names:?}");
}

#[test]
fn collection_pngs_send_the_wallpaper_through_the_decode_worker() {
    let d = collection_card(&["duck.png"], &["Golden Sun.png"]);
    let a = on_collection(&d, "Castlevania", WallpaperPick::File("duck.png".into()));
    assert!(a.wallpapers_preload());
    let plain = collection_card(&["duck.png"], &[]);
    let b = on_collection(&plain, "Castlevania", WallpaperPick::File("duck.png".into()));
    assert!(!b.wallpapers_preload());
}

#[test]
fn collection_pngs_are_read_at_boot_not_every_frame() {
    let d = collection_card(&[], &[]);
    let mut a = on_collection(&d, "Golden Sun", WallpaperPick::None);
    assert_eq!(a.shown_wallpaper(), None);
    write_png(&d.path().join("Wallpapers/Collections"), "Golden Sun.png");
    assert_eq!(a.shown_wallpaper(), None);
    assert!(!a.wallpapers_preload());
    let mut b = App::boot(d.path());
    assert_eq!(
        b.shown_wallpaper().as_deref(),
        Some("Collections/Golden Sun.png")
    );
}

fn booted_with(wallpaper: WallpaperPick) -> (tempfile::TempDir, App) {
    let (d, _) = papers(&[]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wallpaper,
            ..SlotState::default()
        },
    )
    .unwrap();
    let a = App::boot(d.path());
    (d, a)
}

#[test]
fn the_first_boot_puts_floppys_wallpaper_and_slots_desk_on_the_card() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let a = App::boot(d.path());
    let dir = d.path().join("Wallpapers");
    assert_eq!(
        std::fs::read(dir.join("Floppy.png")).unwrap(),
        slot_ui::FLOPPY_WALLPAPER_PNG
    );
    assert_eq!(
        std::fs::read(dir.join("Bureau.png")).unwrap(),
        slot_ui::SLOT_WALLPAPER_PNG
    );
    assert_eq!(
        std::fs::read(dir.join("Bureau flou.png")).unwrap(),
        slot_ui::SLOT_BLUR_WALLPAPER_PNG
    );
    assert!(!dir.join("Slot.png").exists());
    assert_eq!(a.wallpaper(), WallpaperPick::File("Floppy.png".into()));
    let saved = slot_store::read_slot_state(d.path());
    assert_eq!(saved.wallpaper, WallpaperPick::File("Floppy.png".into()));
    assert!(saved.wallpapers_given);
}

#[test]
fn the_pixel_wallpapers_are_given_once_and_stay_deleted() {
    let (d, a) = booted_with(WallpaperPick::Default);
    let dir = d.path().join("Wallpapers");
    for (name, bytes) in slot_ui::PIXEL_WALLPAPERS {
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), bytes, "{name}");
    }
    assert!(slot_store::read_slot_state(d.path()).pixel_wallpapers_given);
    drop(a);
    let gone = slot_ui::PIXEL_WALLPAPERS[0].0;
    std::fs::remove_file(dir.join(gone)).unwrap();
    App::boot(d.path());
    assert!(!dir.join(gone).exists());
}

#[test]
fn default_blur_moves_to_the_blurred_desk() {
    let (_d, a) = booted_with(WallpaperPick::Blur);
    assert_eq!(a.wallpaper(), WallpaperPick::File("Bureau flou.png".into()));
}

#[test]
fn another_pick_is_kept_when_slots_wallpapers_arrive() {
    let (d, a) = booted_with(WallpaperPick::Shelf);
    assert_eq!(a.wallpaper(), WallpaperPick::Shelf);
    assert!(d.path().join("Wallpapers/Floppy.png").exists());
    assert!(d.path().join("Wallpapers/Bureau.png").exists());
}

#[test]
fn deleted_slot_wallpapers_stay_deleted() {
    let (d, _) = booted_with(WallpaperPick::Default);
    let dir = d.path().join("Wallpapers");
    for name in ["Floppy.png", "Bureau.png", "Bureau flou.png"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    let a = App::boot(d.path());
    for name in ["Floppy.png", "Bureau.png", "Bureau flou.png"] {
        assert!(!dir.join(name).exists(), "{name} came back");
    }
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::None);
}

#[test]
fn a_users_floppy_png_is_not_overwritten() {
    let (d, dir) = papers(&["Floppy.png"]);
    let mine = std::fs::read(dir.join("Floppy.png")).unwrap();
    App::boot(d.path());
    assert_eq!(std::fs::read(dir.join("Floppy.png")).unwrap(), mine);
    assert_eq!(
        std::fs::read(dir.join("Bureau flou.png")).unwrap(),
        slot_ui::SLOT_BLUR_WALLPAPER_PNG
    );
}

/// A card from before Floppy: slot's desk under its old names, picked, wallpapers given.
fn slot_era_card(pick: &str) -> (tempfile::TempDir, PathBuf) {
    let (d, dir) = papers(&[]);
    std::fs::write(dir.join("Slot.png"), slot_ui::SLOT_WALLPAPER_PNG).unwrap();
    std::fs::write(dir.join("Slot Blur.png"), slot_ui::SLOT_BLUR_WALLPAPER_PNG).unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wallpaper: WallpaperPick::File(pick.into()),
            wallpapers_given: true,
            pixel_wallpapers_given: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    (d, dir)
}

#[test]
fn the_h700_pack_is_installed_once_and_keeps_custom_wallpapers() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let names = [
        "Cosmos.png",
        "Crépuscule.png",
        "Désert.png",
        "Floppy.png",
        "Forêt.png",
        "Montagnes.png",
        "Retro Game Corps.png",
        "TechDweeb.png",
        "Ville la nuit.png",
    ];
    let formats = ["640x480", "720x480", "720x720"];
    let pack = d.path().join("System/Wallpapers");
    for dir in std::iter::once(pack.clone()).chain(
        formats
            .into_iter()
            .map(|format| pack.join("Formats").join(format)),
    ) {
        std::fs::create_dir_all(&dir).unwrap();
        for name in names {
            write_png(&dir, name);
        }
    }
    let library = d.path().join("Wallpapers");
    std::fs::create_dir_all(&library).unwrap();
    write_png_with_value(&library, "TechDweeb.png", 127);
    let custom = std::fs::read(library.join("TechDweeb.png")).unwrap();

    let app = App::boot(d.path());
    assert_eq!(app.wallpaper_files(), names);
    assert_eq!(
        slot_store::read_slot_state(d.path()).wallpaper,
        WallpaperPick::File("Floppy.png".into())
    );
    assert_eq!(
        std::fs::read(library.join("TechDweeb.png")).unwrap(),
        custom
    );
    for format in formats {
        let variants = library.join("Formats").join(format);
        assert!(variants.join("Retro Game Corps.png").is_file());
        assert!(!variants.join("TechDweeb.png").exists());
    }

    std::fs::remove_file(library.join("Cosmos.png")).unwrap();
    assert!(!App::boot(d.path())
        .wallpaper_files()
        .iter()
        .any(|name| name == "Cosmos.png"));
}

#[test]
fn older_cards_get_the_palettes_once_without_overwriting_custom_files() {
    let (d, dir) = slot_era_card("Floppy.png");
    let (custom, _) = slot_ui::RETRO_PALETTES[0];
    let (deleted, original) = slot_ui::RETRO_PALETTES[1];
    std::fs::write(dir.join(custom), b"my wallpaper").unwrap();
    drop(App::boot(d.path()));
    assert_eq!(std::fs::read(dir.join(custom)).unwrap(), b"my wallpaper");
    assert_eq!(std::fs::read(dir.join(deleted)).unwrap(), original);
    std::fs::remove_file(dir.join(deleted)).unwrap();
    drop(App::boot(d.path()));
    assert!(!dir.join(deleted).exists());
}

#[test]
fn slots_desk_takes_its_floppy_name_and_the_pick_follows_it() {
    let (d, dir) = slot_era_card("Slot Blur.png");
    let a = App::boot(d.path());
    assert!(!dir.join("Slot.png").exists());
    assert!(!dir.join("Slot Blur.png").exists());
    assert_eq!(
        std::fs::read(dir.join("Bureau.png")).unwrap(),
        slot_ui::SLOT_WALLPAPER_PNG
    );
    assert_eq!(
        std::fs::read(dir.join("Bureau flou.png")).unwrap(),
        slot_ui::SLOT_BLUR_WALLPAPER_PNG
    );
    assert_eq!(
        std::fs::read(dir.join("Floppy.png")).unwrap(),
        slot_ui::FLOPPY_WALLPAPER_PNG,
        "Floppy's own wallpaper did not join the desk"
    );
    let want = WallpaperPick::File("Bureau flou.png".into());
    assert_eq!(a.wallpaper(), want);
    assert_eq!(slot_store::read_slot_state(d.path()).wallpaper, want);
    drop(a);
    // Done once: deleting Floppy.png afterwards sticks.
    std::fs::remove_file(dir.join("Floppy.png")).unwrap();
    App::boot(d.path());
    assert!(!dir.join("Floppy.png").exists());
}

#[test]
fn a_slot_png_the_player_drew_keeps_its_name() {
    let (d, dir) = slot_era_card("Slot.png");
    write_png(&dir, "Slot.png");
    let mine = std::fs::read(dir.join("Slot.png")).unwrap();
    let a = App::boot(d.path());
    assert_eq!(std::fs::read(dir.join("Slot.png")).unwrap(), mine);
    assert!(!dir.join("Bureau.png").exists());
    assert_eq!(a.wallpaper(), WallpaperPick::File("Slot.png".into()));
    // The untouched blurred desk still moves.
    assert!(dir.join("Bureau flou.png").exists());
}

#[test]
fn cycling_right_after_a_wallpaper_is_deleted_never_picks_it() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a.png", "b.png", "c.png"] {
        write_png(&dir, name);
    }
    std::fs::write(d.path().join("Config/retro-palettes-v1"), b"1\n").unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            pixel_wallpapers_given: true,
            wallpaper: WallpaperPick::File("a.png".into()),
            ..SlotState::default()
        },
    )
    .unwrap();
    let (mut a, _clock) = common::app_booting_at(d.path(), common::CLOCK_IS_SET);
    assert!(matches!(a.phase(), slot::app::Phase::Shelf), "{:?}", a.phase());
    let press = |a: &mut App, btn: slot_input::Btn| {
        a.apply(slot_input::Action::GbaDown(btn));
        a.apply(slot_input::Action::GbaUp(btn));
    };
    let row = slot_ui::QuickRow::Wallpaper;
    a.apply(slot_input::Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(&mut a, slot_input::Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(&mut a, slot_input::Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row));
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::File("a.png".into()));
    std::fs::remove_file(dir.join("b.png")).unwrap();
    press(&mut a, slot_input::Btn::Right);
    let picked = a.wallpaper();
    assert_ne!(picked, WallpaperPick::File("b.png".into()), "picked the deleted wallpaper");
    assert!(
        matches!(&picked, WallpaperPick::File(name) if dir.join(name).is_file()),
        "{picked:?}"
    );
}

#[test]
fn the_collection_art_is_given_once_and_stays_deleted() {
    let (d, _) = papers(&[]);
    let packaged = d.path().join("System/Wallpapers/Collections");
    std::fs::create_dir_all(&packaged).unwrap();
    let names = ["Castlevania.png", "Mario.png", "The Legend of Zelda.png"];
    for name in names {
        write_png(&packaged, name);
    }
    write_slot_state(d.path(), &SlotState { clock_set: true, ..SlotState::default() }).unwrap();
    let a = App::boot(d.path());
    let shelves = d.path().join("Wallpapers/Collections");
    for name in names {
        assert!(shelves.join(name).is_file(), "{name}");
        assert!(d.path().join("Wallpapers").join(name).is_file(), "{name}");
    }
    assert!(slot_store::read_slot_state(d.path()).collection_wallpapers_given);
    drop(a);
    std::fs::remove_file(shelves.join(names[0])).unwrap();
    App::boot(d.path());
    assert!(!shelves.join(names[0]).exists());
}
