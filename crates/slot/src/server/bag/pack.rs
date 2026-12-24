//! Makes the bag: one zip in `Cache/bag`, its manifest first.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use super::check::{check, Checked, FORMAT, MANIFEST, MAX_ARCHIVE};
use super::contents::{entries, BagFile};
use super::{go_on, room_for, Fault, DIR};
use crate::server::Measure;
use crate::sync::files::day;

pub const OUT: &str = "out.zip";

/// The bag of this card, and how many files it could not take. The one made before goes first.
pub fn pack(root: &Path, measure: Measure, stop: &AtomicBool) -> Result<(PathBuf, usize), Fault> {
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
    let made = write(root, &out, &files, skipped, stop)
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
    for file in files {
        go_on(stop)?;
        zip.start_file(file.name.as_str(), options)
            .map_err(io::Error::from)?;
        // Its size when it was listed: more would be another file.
        io::copy(
            &mut File::open(root.join(&file.name))?.take(file.size),
            &mut zip,
        )?;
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
}
