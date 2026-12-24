//! Makes the bag: one zip in `Cache/bag`, its manifest first.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::check::{check, FORMAT, MANIFEST, MAX_ARCHIVE};
use super::contents::{entries, BagFile};
use super::{room_for, Fault, DIR};
use crate::server::Measure;
use crate::sync::files::day;

pub const OUT: &str = "out.zip";

/// The bag of this card. The one made before goes first.
pub fn pack(root: &Path, measure: Measure) -> Result<PathBuf, Fault> {
    let out = root.join(DIR).join(OUT);
    drop_file(&out)?;
    let (files, skipped) = entries(root)?;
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
    let made = write(root, &out, &files, skipped)
        .map_err(Fault::from)
        .and_then(|()| check(&out).map_err(Fault::from))
        .and_then(|checked| match checked.items.len() == files.len() {
            true => Ok(()),
            false => Err(Fault::new(500, "card", "the bag does not read back")),
        });
    if made.is_err() {
        let _ = fs::remove_file(&out);
    }
    made.map(|()| out)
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

fn write(root: &Path, out: &Path, files: &[BagFile], skipped: usize) -> io::Result<()> {
    let mut zip = ZipWriter::new(BufWriter::new(File::create(out)?));
    let options = SimpleFileOptions::default();
    let manifest = json!({
        "format": FORMAT,
        "floppy": env!("SLOT_VERSION"),
        "made": today(),
        "files": files.len(),
        "skipped": skipped,
    });
    zip.start_file(MANIFEST, options)?;
    zip.write_all(manifest.to_string().as_bytes())?;
    for file in files {
        zip.start_file(file.name.as_str(), options)?;
        // Its size when it was listed: more would be another file.
        io::copy(
            &mut File::open(root.join(&file.name))?.take(file.size),
            &mut zip,
        )?;
    }
    let file = zip.finish()?.into_inner().map_err(|e| e.into_error())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::bag::check::{open, read};
    use crate::server::{Space, RESERVE};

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
        let out = pack(d.path(), roomy).unwrap();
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
        let held = check(&out).unwrap();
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
        let refused = pack(d.path(), short).unwrap_err();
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
        assert_eq!(pack(d.path(), roomy).unwrap_err().status, 413);
    }
}
