use super::*;
use crate::cart_workers_tests::png_of;
use crate::server::space::space;
use slot_store::{scan_platform, Platform};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const PLAYER: (u32, u32) = (64, 40);
const OTHER: (u32, u32) = (80, 50);

fn put(root: &Path, rel: &str, data: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn card(tag: &str, rom: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    put(d.path(), &format!("Games/{tag}/{rom}"), b"rom");
    d
}

fn the_game(root: &Path, platform: Platform) -> Cart {
    scan_platform(root, platform).unwrap().remove(0)
}

/// Asks as the page does, the sources answering `found`.
fn ask(root: &Path, platform: Platform, method: &str, query: &[(&str, &str)], found: Find) -> (u16, Value) {
    let req = Request {
        method: method.into(),
        path: Vec::new(),
        query: query.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        headers: HashMap::new(),
        body: Body::from_bytes(Vec::new()),
        stop: Arc::new(AtomicBool::new(false)),
    };
    match pictures(root, &the_game(root, platform), &req, space, found) {
        Reply::Json(status, body) => (status, serde_json::from_str(&body).unwrap()),
        Reply::File(path) => (200, json!(path.to_string_lossy())),
        _ => panic!("another kind of answer"),
    }
}

fn offline(_: &Cart, _: Source) -> Result<Option<Vec<u8>>, UpdateFail> {
    Err(UpdateFail::Offline)
}

const LABEL: &str = "Labels/GBA/Alpha.png";

#[test]
fn an_image_nobody_noted_is_unknown_and_one_noted_is_named() {
    let d = card("GBA", "Alpha.gba");
    let told = || ask(d.path(), Platform::Gba, "GET", &[], &offline).1;
    assert_eq!(told()["current"], Value::Null);
    assert_eq!(told()["sources"], json!(["floppy-art", "slot"]));
    put(d.path(), LABEL, &png_of(PLAYER));
    assert_eq!(told()["current"]["source"], Value::Null);
    assert_eq!(told()["current"]["region"], Value::Null);
    source::note(d.path(), &png_of(PLAYER), Source::Floppy, Some("fr"));
    assert_eq!(told()["current"]["source"], "floppy-art");
    assert_eq!(told()["current"]["region"], "fr");
}

#[test]
fn a_picture_found_changes_nothing_until_it_is_taken_and_the_old_one_comes_back() {
    let d = card("GBA", "Alpha.gba");
    let (root, old, new) = (d.path(), png_of(PLAYER), png_of(OTHER));
    put(root, LABEL, &old);
    source::note(root, &old, Source::Player, None);
    let find = |_: &Cart, from: Source| {
        source::note(root, &new, from, Some("us"));
        Ok(Some(new.clone()))
    };
    let post = |query: &[(&str, &str)]| ask(root, Platform::Gba, "POST", query, &find);
    let (status, found) = post(&[("find", "slot")]);
    assert_eq!((status, &found["source"], &found["region"]), (200, &json!("slot"), &json!("us")));
    assert_eq!(fs::read(root.join(LABEL)).unwrap(), old, "replaced before it was chosen");

    assert_eq!(post(&[("use", found["id"].as_str().unwrap())]).0, 200);
    assert_eq!(fs::read(root.join(LABEL)).unwrap(), new);
    let told = ask(root, Platform::Gba, "GET", &[], &offline).1;
    assert_eq!(told["current"], found);
    assert_eq!(told["previous"][0]["source"], "player");

    assert_eq!(post(&[("use", told["previous"][0]["id"].as_str().unwrap())]).0, 200);
    assert_eq!(fs::read(root.join(LABEL)).unwrap(), old);
    let told = ask(root, Platform::Gba, "GET", &[], &offline).1;
    assert_eq!(told["previous"], json!([found]), "the one taken away is kept too");
}

#[test]
fn nothing_is_replaced_when_the_old_image_cannot_be_copied() {
    let d = card("GBA", "Alpha.gba");
    let (root, old) = (d.path(), png_of(PLAYER));
    put(root, LABEL, &old);
    put(root, "Backups", b"a file where the copies go");
    let find = |_: &Cart, _: Source| Ok(Some(png_of(OTHER)));
    let found = ask(root, Platform::Gba, "POST", &[("find", "slot")], &find).1;
    let (status, _) = ask(root, Platform::Gba, "POST", &[("use", found["id"].as_str().unwrap())], &find);
    assert_eq!(status, 500);
    assert_eq!(fs::read(root.join(LABEL)).unwrap(), old);
}

#[test]
fn a_source_that_fails_a_source_with_nothing_and_a_wrong_ask_are_told_apart() {
    let d = card("GBA", "Alpha.gba");
    let post = |query: &[(&str, &str)], find: Find| ask(d.path(), Platform::Gba, "POST", query, find).0;
    assert_eq!(post(&[("find", "slot")], &offline), 502);
    assert_eq!(post(&[("find", "slot")], &|_, _| Ok(None)), 404);
    // A disc's source, a picture's origin that is no source, and nothing known.
    for from in ["launchbox", "player", "romm", ""] {
        assert_eq!(post(&[("find", from)], &|_, _| panic!("asked")), 400, "{from}");
    }
    for id in ["", "../../Config/romm.conf", "00000000-1"] {
        assert_eq!(post(&[("use", id)], &offline), 404, "{id}");
    }
    assert_eq!(post(&[], &offline), 400);
}

#[test]
fn a_picture_is_shown_on_the_games_own_cart_a_psp_one_in_its_umd() {
    for (platform, tag, rom) in [(Platform::Gba, "GBA", "Alpha.gba"), (Platform::Psp, "PSP", "Alpha.iso")] {
        let d = card(tag, rom);
        let root = d.path();
        put(root, &format!("Labels/{tag}/Alpha.png"), &png_of(PLAYER));
        let id = source::id(&png_of(PLAYER));
        let (status, file) = ask(root, platform, "GET", &[("see", &id)], &offline);
        assert_eq!(status, 200, "{tag}: {file}");
        let webp = fs::read(file.as_str().unwrap()).unwrap();
        let shown = image_webp::WebPDecoder::new(std::io::Cursor::new(&webp)).unwrap().dimensions();
        let face = crate::cart_build::face(root, &the_game(root, platform));
        assert_eq!(shown, (face.w, face.h), "{tag}: not the cart of the shelf");
    }
}

#[test]
fn every_console_names_the_sources_it_has_and_a_port_none() {
    let of = |platform: Platform, rom: &str| {
        let d = card(platform.dir_name(), rom);
        ask(d.path(), platform, "GET", &[], &offline).1["sources"].clone()
    };
    assert_eq!(of(Platform::Psp, "Alpha.iso"), json!(["floppy-art", "launchbox", "libretro"]));
    assert_eq!(of(Platform::Snes, "Alpha.sfc"), json!(["floppy-art", "launchbox", "libretro"]));
    assert_eq!(of(Platform::NeoGeo, "mslug.zip"), json!(["floppy-art"]));
    assert_eq!(of(Platform::Port, "Alpha.port"), json!([]));
}

#[test]
fn the_pictures_of_the_game_looked_at_outlive_the_old_ones() {
    let d = card("GBA", "Alpha.gba");
    let dir = d.path().join(FOUND);
    fs::create_dir_all(&dir).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for n in 0..FOUND_MAX + 5 {
        let file = fs::File::create(dir.join(format!("{n}.png"))).unwrap();
        file.set_modified(old).unwrap();
    }
    let post = |query: &[(&str, &str)], find: Find| ask(d.path(), Platform::Gba, "POST", query, find);
    let first = post(&[("find", "slot")], &|_, _| Ok(Some(png_of(OTHER)))).1;
    assert_eq!(post(&[("find", "floppy-art")], &|_, _| Ok(Some(png_of(PLAYER)))).0, 200);
    assert!(fs::read_dir(&dir).unwrap().count() <= FOUND_MAX + 1);
    assert_eq!(post(&[("use", first["id"].as_str().unwrap())], &offline).0, 200);
}

#[test]
fn a_label_that_does_not_read_is_there_and_of_unknown_origin() {
    let d = card("GBA", "Alpha.gba");
    put(d.path(), LABEL, b"");
    fs::File::options().write(true).open(d.path().join(LABEL)).unwrap()
        .set_len(slot_ui::MAX_PICTURE_BYTES + 1).unwrap();
    let told = ask(d.path(), Platform::Gba, "GET", &[], &offline).1;
    assert_eq!(told["current"], json!({ "id": "", "source": null, "region": null }));
}
