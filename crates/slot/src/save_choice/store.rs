//! `Config/save-choices.json`: the choices waiting for the player.
//!
//! Without it, or when it does not read, nothing is asked: the copies are in `Backups/sync` all
//! the same. One of a newer Floppy is left as it is.

use std::io::ErrorKind;
use std::path::Path;

use serde_json::{json, Value};
use slot_store::{Core, Platform};

use super::{game_of, resume_path, Aside, Choice};
use crate::save_backup::whole;
use crate::sync::files::{allowed, day_start, BACKUPS};
use crate::sync::proto;

pub const FILE: &str = "Config/save-choices.json";
const VERSION: u64 = 1;

/// The choices noted. One that names a file it has no business with is left out.
pub fn load(root: &Path) -> Vec<Choice> {
    match read(root) {
        Ok(Some(file)) if version(&file) == Some(VERSION) => file["choices"]
            .as_array()
            .map(|all| all.iter().filter_map(parse).collect())
            .unwrap_or_default(),
        Ok(_) => Vec::new(),
        Err(e) => {
            eprintln!("slot: save choice: {FILE}: not read: {e}");
            Vec::new()
        }
    }
}

/// Writes all the choices. Refused over a file of a newer Floppy, or one the card does not give.
pub fn save(root: &Path, all: &[Choice]) -> std::io::Result<()> {
    let there = read(root)?;
    if there.is_some_and(|file| version(&file).is_some_and(|v| v > VERSION)) {
        return Err(std::io::Error::other("noted by a newer version"));
    }
    let path = root.join(FILE);
    if all.is_empty() {
        return match std::fs::remove_file(&path) {
            Ok(()) => {
                slot_store::sync_dir(&path);
                Ok(())
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
    }
    let choices: Vec<Value> = all.iter().map(to_json).collect();
    let text = json!({ "version": VERSION, "choices": choices }).to_string();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    slot_store::atomic_write(&path, text.as_bytes())
}

/// Takes the note of `game` away. Its copies stay.
pub fn forget(root: &Path, game: &str) -> std::io::Result<()> {
    let mut all = load(root);
    let before = all.len();
    all.retain(|choice| choice.game != game);
    match all.len() == before {
        true => Ok(()),
        false => save(root, &all),
    }
}

/// What the notes name, whatever version wrote them: a copy still waiting is not purged.
pub struct Named(String);

impl Named {
    pub fn read(root: &Path) -> std::io::Result<Named> {
        match std::fs::read(root.join(FILE)) {
            Ok(bytes) => Ok(Named(String::from_utf8_lossy(&bytes).into_owned())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Named(String::new())),
            Err(e) => Err(e),
        }
    }

    /// `path` is from the root of the card.
    pub fn has(&self, path: &str) -> bool {
        self.0.contains(&Value::from(path).to_string())
    }
}

/// `None` without a file. One that is not JSON is `Null`: it may be written over.
fn read(root: &Path) -> std::io::Result<Option<Value>> {
    match std::fs::read(root.join(FILE)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes).unwrap_or(Value::Null))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn version(file: &Value) -> Option<u64> {
    file["version"].as_u64()
}

fn to_json(choice: &Choice) -> Value {
    let list = |all: &[Aside]| -> Vec<Value> {
        all.iter()
            .map(|a| json!({ "path": a.path, "copy": a.copy }))
            .collect()
    };
    json!({
        "game": choice.game,
        "from": choice.from,
        "from_name": choice.from_name,
        "mine_time": choice.mine_time,
        "files": list(&choice.files),
        "resumes": list(&choice.resumes),
        "back": choice.back,
    })
}

fn parse(v: &Value) -> Option<Choice> {
    let text = |key: &str| v[key].as_str().map(str::to_string);
    let list = |key: &str| -> Option<Vec<Aside>> {
        let one = |a: &Value| {
            Some(Aside {
                path: a["path"].as_str()?.to_string(),
                copy: a["copy"].as_str()?.to_string(),
            })
        };
        v[key].as_array()?.iter().map(one).collect()
    };
    let choice = Choice {
        game: text("game")?,
        from: text("from").filter(|id| proto::id_ok(id))?,
        from_name: proto::clean_name(&text("from_name")?),
        mine_time: v["mine_time"].as_u64()?,
        files: list("files")?,
        resumes: list("resumes")?,
        back: v["back"].as_bool()?,
    };
    let of_it = |a: &Aside| {
        allowed(&a.path) && game_of(&a.path).as_ref() == Some(&choice.game) && is_copy_of_it(a)
    };
    let saves = choice.files.iter().all(|a| of_it(a) || is_in_whole(a, &choice.game));
    let resumes = choice.resumes.iter().all(|a| is_resume(&a.path) && is_copy_of_it(a));
    (!choice.files.is_empty() && saves && resumes).then_some(choice)
}

/// A file of a copy the player puts back ([`whole`]). A port may keep some whose names no sync
/// takes.
fn is_in_whole(a: &Aside, game: &str) -> bool {
    whole::goes_to(&a.copy) == Some(a.path.as_str())
        && whole::game_in(&a.path).is_some_and(|g| g.eq_ignore_ascii_case(game))
}

/// `States/<console>/<core>/<game>/resume.state`, and nothing else.
fn is_resume(path: &str) -> bool {
    let ["States", system, core, stem, _] = path.split('/').collect::<Vec<_>>()[..] else {
        return false;
    };
    let clean = !stem.is_empty() && !stem.starts_with('.') && !stem.contains(['\\', '\0']);
    clean
        && Platform::ALL.iter().any(|p| p.dir_name() == system)
        && Core::ALL
            .into_iter()
            .any(|c| c.as_str() == core && resume_path(system, c, stem) == path)
}

/// `Backups/sync/<date>/<path>`, with the second it was made after it or not.
fn is_copy_of_it(a: &Aside) -> bool {
    let dated = a
        .copy
        .strip_prefix(BACKUPS)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.split_once('/'));
    let Some((day, path)) = dated else {
        return false;
    };
    let Some(end) = path.strip_prefix(a.path.as_str()) else {
        return false;
    };
    let second = |end: &str| !end.is_empty() && end.bytes().all(|b| b.is_ascii_digit());
    day_start(day).is_some() && (end.is_empty() || end.strip_prefix('.').is_some_and(second))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aside(path: &str, end: &str) -> Aside {
        Aside {
            path: path.to_string(),
            copy: format!("{BACKUPS}/2026-12-25/{path}{end}"),
        }
    }

    fn emerald() -> Choice {
        Choice {
            game: "Saves/GBA/Emerald \"2\".sav".to_string(),
            from: "bbbb0002".to_string(),
            from_name: "Salon".to_string(),
            mine_time: 42,
            files: vec![aside("Saves/GBA/Emerald \"2\".sav", "")],
            resumes: vec![aside(
                "States/GBA/mgba/Emerald \"2\"/resume.state",
                ".1798156800",
            )],
            back: false,
        }
    }

    #[test]
    fn a_choice_comes_back_as_noted_and_names_its_copies() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path()).is_empty());
        save(d.path(), &[emerald()]).unwrap();
        assert_eq!(load(d.path()), [emerald()]);
        let named = Named::read(d.path()).unwrap();
        assert!(named.has(&emerald().files[0].copy));
        assert!(named.has(&emerald().resumes[0].copy));
        assert!(!named.has(&format!("{}.7", emerald().files[0].copy)));
        forget(d.path(), &emerald().game).unwrap();
        assert!(load(d.path()).is_empty());
        assert!(!d.path().join(FILE).exists());
    }

    #[test]
    fn a_note_leads_nowhere_else_on_the_card() {
        let d = tempfile::tempdir().unwrap();
        let wrong: [fn(&mut Choice); 9] = [
            |c| c.game = "Saves/GBA/Ruby.sav".to_string(),
            |c| c.files.clear(),
            |c| c.files[0].path = "Config/slot.state".to_string(),
            |c| c.files[0].copy = "Backups/web/2026-12-25/Saves/GBA/Emerald.sav".to_string(),
            |c| c.files[0].copy = c.files[0].copy.replace("2026-12-25", ".."),
            |c| c.files[0].copy.push_str(".old"),
            |c| c.resumes[0] = aside("States/GBA/mgba/../resume.state", ""),
            |c| c.resumes[0] = aside("States/GBA/mgba/Emerald/2026.state", ""),
            |c| c.from = "../..".to_string(),
        ];
        for (n, change) in wrong.into_iter().enumerate() {
            let mut choice = emerald();
            change(&mut choice);
            save(d.path(), &[choice]).unwrap();
            assert!(load(d.path()).is_empty(), "{n}");
        }
    }

    #[test]
    fn a_file_of_a_newer_version_is_left_as_it_is() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        let newer = format!(
            r#"{{"version":2,"choices":[{{"kept":"{}"}}]}}"#,
            "Backups/sync/2026-12-25/Saves/GBA/a.sav"
        );
        std::fs::write(d.path().join(FILE), &newer).unwrap();
        assert!(load(d.path()).is_empty());
        assert!(save(d.path(), &[emerald()]).is_err());
        assert_eq!(std::fs::read_to_string(d.path().join(FILE)).unwrap(), newer);
        let named = Named::read(d.path()).unwrap();
        assert!(named.has("Backups/sync/2026-12-25/Saves/GBA/a.sav"));
    }
}
