//! Makes the bag: one zip in `Cache/bag`, its manifest first.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use slot_store::{known_slot_state, write_slot_state, SlotState};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::check::{check, Checked, FORMAT, MANIFEST, MAX_ARCHIVE};
use super::contents::{collection_bytes, collection_name, entries, BagFile, STATE};
use super::unpack::{keep_card_keys, READ};
use super::{go_on, room_for, Fault, DIR};
use crate::server::Measure;
use crate::sync::files::day;

pub const OUT: &str = "out.zip";

/// The bag of this card, and how many files it could not take. The one made before goes first.
pub fn pack(root: &Path, measure: Measure, stop: &AtomicBool) -> Result<(PathBuf, usize), Fault> {
    let out = root.join(DIR).join(OUT);
    drop_file(&out)?;
    let (mut files, mut skipped) = entries(root)?;
    let mut state = Vec::new();
    if let Some(at) = files.iter().position(|f| f.name == STATE) {
        match settings(root)? {
            Some(text) => {
                files[at].size = text.len() as u64;
                state = text;
            }
            // No card would take it either.
            None => {
                files.remove(at);
                skipped += 1;
            }
        }
    }
    let size: u64 = files.iter().map(|f| f.size).sum();
    if size > MAX_ARCHIVE {
        return Err(Fault::new(
            413,
            "too_big",
            "the saves are too big for one bag",
        ));
    }
    room_for(root, size, measure)?;
    fs::create_dir_all(root.join(DIR))?;
    // A bag no console would take must not be all the player leaves a card with.
    let made = write(root, &out, &files, &state, skipped, stop)
        .and_then(|()| check(&out, stop).map_err(Fault::from))
        .and_then(|checked| match holds(&checked, &files) {
            true => Ok(()),
            false => Err(Fault::new(500, "card", "the bag does not read back")),
        });
    if made.is_err() {
        let _ = fs::remove_file(&out);
    }
    made.map(|()| (out, skipped))
}

/// `slot.state` without what speaks of this card or this console, its name first: a bag may be
/// given to somebody, and the card it goes to keeps its own. None when it does not read.
fn settings(root: &Path) -> io::Result<Option<Vec<u8>>> {
    let Some(mut state) = known_slot_state(root) else {
        return Ok(None);
    };
    let none = SlotState::default();
    keep_card_keys(&mut state, &none);
    // The lists have their own files.
    (state.recents, state.favorites, state.finished) = Default::default();
    state.unread = none.unread;
    let at = root.join(DIR).join(READ);
    fs::create_dir_all(at.join("Config"))?;
    let text = write_slot_state(&at, &state).and_then(|()| fs::read(at.join(STATE)));
    let _ = fs::remove_dir_all(&at);
    text.map(Some)
}

pub fn today() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    day(now.map_or(0, |d| d.as_secs()))
}

pub fn drop_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Whether the bag reads back as every file listed, whole.
fn holds(checked: &Checked, files: &[BagFile]) -> bool {
    let held = checked.items.iter().map(|i| (&i.path, i.size));
    held.eq(files.iter().map(|f| (&f.name, f.size)))
}

fn write(
    root: &Path,
    out: &Path,
    files: &[BagFile],
    state: &[u8],
    skipped: usize,
    stop: &AtomicBool,
) -> Result<(), Fault> {
    let mut zip = ZipWriter::new(BufWriter::new(File::create(out)?));
    let options = SimpleFileOptions::default();
    let manifest = json!({
        "format": FORMAT,
        "floppy": env!("SLOT_VERSION"),
        "made": today(),
        "files": files.len(),
        "skipped": skipped,
    });
    zip.start_file(MANIFEST, options).map_err(io::Error::from)?;
    zip.write_all(manifest.to_string().as_bytes())?;
    let mut chunk = vec![0; 64 * 1024];
    for file in files {
        go_on(stop)?;
        zip.start_file(file.name.as_str(), options)
            .map_err(io::Error::from)?;
        if file.name == STATE {
            zip.write_all(state)?;
            continue;
        }
        let unread = |e: io::Error| Fault::unread(&file.name, &e);
        if collection_name(&file.name).is_some() {
            zip.write_all(&collection_bytes(root, &file.name).map_err(unread)?)?;
            continue;
        }
        // Its size when it was listed: more would be another file.
        let mut from = File::open(root.join(&file.name))
            .map_err(unread)?
            .take(file.size);
        loop {
            let n = from.read(&mut chunk).map_err(unread)?;
            if n == 0 {
                break;
            }
            zip.write_all(&chunk[..n])?;
        }
    }
    let out = zip.finish().map_err(io::Error::from)?;
    let file = out.into_inner().map_err(|e| e.into_error())?;
    Ok(file.sync_all()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::bag::check::{open, read};
    use crate::server::{Space, RESERVE};

    static GO: AtomicBool = AtomicBool::new(false);

    fn put(root: &Path, path: &str, body: &[u8]) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    fn roomy(_: &Path) -> Space {
        Space {
            total: 1 << 40,
            free: 1 << 39,
            largest: None,
        }
    }

    #[test]
    fn the_bag_holds_what_the_card_lists_the_manifest_first() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/GBA/Alpha.sav", b"alpha");
        put(d.path(), "Saves/GBA/Beta.sav", &[7; 5000]);
        put(d.path(), "Config/controls.txt", b"a=b\n");
        put(d.path(), "Config/guides.txt", b"\xff");
        put(d.path(), "Config/wifi.conf", b"psk=secret");
        put(d.path(), &format!("{DIR}/{OUT}"), b"the one before");
        let (out, skipped) = pack(d.path(), roomy, &GO).unwrap();
        assert_eq!(skipped, 1);
        let mut zip = open(&out).unwrap();
        assert_eq!(zip.by_index(0).unwrap().name(), MANIFEST);
        let made: serde_json::Value = serde_json::from_reader(zip.by_index(0).unwrap()).unwrap();
        assert_eq!((&made["format"], &made["files"]), (&json!(1), &json!(3)));
        assert_eq!(
            (&made["skipped"], &made["made"]),
            (&json!(1), &json!(today()))
        );
        assert_eq!(made["floppy"], env!("SLOT_VERSION"));
        let (listed, _) = entries(d.path()).unwrap();
        let held = check(&out, &GO).unwrap();
        let names: Vec<_> = held.items.iter().map(|i| &i.path).collect();
        assert_eq!(names, listed.iter().map(|f| &f.name).collect::<Vec<_>>());
        for item in &held.items {
            let there = fs::read(d.path().join(&item.path)).unwrap();
            assert_eq!(read(&mut zip, item).unwrap(), there, "{}", item.path);
        }
    }

    #[test]
    fn no_bag_is_begun_on_a_card_without_the_room() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/GBA/Alpha.sav", &[0; 100]);
        let short = |_: &Path| Space {
            total: 1 << 30,
            free: RESERVE + 99,
            largest: None,
        };
        let refused = pack(d.path(), short, &GO).unwrap_err();
        assert_eq!((refused.status, refused.room), (507, Some((100, 99))));
        assert!(!d.path().join(DIR).join(OUT).exists());
    }

    #[test]
    fn more_than_a_bag_holds_is_refused() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("Saves/PS1")).unwrap();
        for i in 0..17 {
            let file = File::create(d.path().join(format!("Saves/PS1/{i}.sav"))).unwrap();
            file.set_len(64 << 20).unwrap();
        }
        assert_eq!(pack(d.path(), roomy, &GO).unwrap_err().status, 413);
    }

    #[test]
    fn a_bag_short_of_what_was_listed_does_not_pass() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/GBA/Alpha.sav", b"alpha");
        let (out, _) = pack(d.path(), roomy, &GO).unwrap();
        let checked = check(&out, &GO).unwrap();
        let of = |name: &str, size| {
            let name = name.to_owned();
            [BagFile { name, size }]
        };
        assert!(holds(&checked, &of("Saves/GBA/Alpha.sav", 5)));
        assert!(!holds(&checked, &of("Saves/GBA/Alpha.sav", 9)));
        assert!(!holds(&checked, &of("Saves/GBA/Other.sav", 5)));
    }

    #[test]
    fn a_page_being_closed_leaves_no_bag() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "Saves/GBA/Alpha.sav", b"alpha");
        let refused = pack(d.path(), roomy, &AtomicBool::new(true)).unwrap_err();
        assert_eq!((refused.status, refused.code), (503, "closing"));
        assert!(!d.path().join(DIR).join(OUT).exists());
    }

    #[test]
    fn a_file_that_does_not_read_is_named() {
        let d = tempfile::tempdir().unwrap();
        let name = "Saves/GBA/Gone.sav".to_owned();
        let files = [BagFile { name, size: 5 }];
        let why = write(d.path(), &d.path().join("x.zip"), &files, &[], 0, &GO).unwrap_err();
        assert_eq!((why.status, why.code), (500, "unread"));
        assert_eq!(why.json()["path"], "Saves/GBA/Gone.sav");
    }

    #[test]
    fn the_settings_go_without_the_name_of_the_console_nor_its_game() {
        use slot_store::{known_slot_state, write_slot_state, Platform, Recent, SlotState};
        let d = tempfile::tempdir().unwrap();
        let game = |stem: &str| Recent {
            platform: Platform::Gba,
            stem: stem.into(),
        };
        let state = SlotState {
            nickname: "Surnom".into(),
            shelf_cart: Some(game("Regarde")),
            cart: Some("Insere".into()),
            volume: 12,
            ..SlotState::default()
        };
        fs::create_dir_all(d.path().join("Config")).unwrap();
        write_slot_state(d.path(), &state).unwrap();
        let (out, _) = pack(d.path(), roomy, &GO).unwrap();
        let held = check(&out, &GO).unwrap();
        let item = held.items.iter().find(|i| i.path == "Config/slot.state");
        let text = read(&mut open(&out).unwrap(), item.unwrap()).unwrap();
        let there = tempfile::tempdir().unwrap();
        put(there.path(), "Config/slot.state", &text);
        assert_eq!(known_slot_state(there.path()).unwrap().volume, 12);
        let text = String::from_utf8(text).unwrap();
        for word in ["Surnom", "Regarde", "Insere"] {
            assert!(!text.contains(word), "{word}");
        }
        // One that does not read is left, and counted.
        put(d.path(), "Config/slot.state", b"brightness=900\n");
        let (out, skipped) = pack(d.path(), roomy, &GO).unwrap();
        assert_eq!((check(&out, &GO).unwrap().items.len(), skipped), (0, 1));
    }
}
