//! The settings Floppy ships for one PSP game, known by the number of its disc. They are put in
//! PPSSPP's settings as the game leaves for it, and taken back once slot starts again.
//!
//! The player's choice comes first. Nothing is put where the game has settings of its own in
//! PPSSPP, where one of the settings is no longer the one Floppy shipped, or where the player
//! turned "Tuned for this game" off.
//!
//! PPSSPP's own file for a game (`ULES00001_ppsspp.ini`) is not used: once it is there PPSSPP
//! writes every setting in it, and the game would stop following Floppy's filter and the player's.

use std::io;
use std::path::{Path, PathBuf};

use slot_store::{atomic_write, plain_file, Cart, Platform};

/// What one game gets. `why` names the measure on the console or the public source behind it.
pub struct Tuned {
    pub id: &'static str,
    pub why: &'static str,
    /// Section, key and value, as `ppsspp.ini` writes them.
    pub set: &'static [(&'static str, &'static str, &'static str)],
}

/// Nothing goes in without a measure on a console with Floppy's PPSSPP, or a public source for the
/// same chip and the same PPSSPP. Empty so far. Measured on an RG34XX SP on 2027-01-01: two skipped
/// frames instead of one in God of War: Ghost of Sparta gain about ten points of speed in a fight
/// and lose a quarter of the pictures, and change nothing in OutRun 2006.
pub const SHIPPED: &[Tuned] = &[];

const PLAYERS: &str = "Saves/PSP/SYSTEM/ppsspp.ini";
const FLOPPYS: &str = "System/PPSSPP/PSP/SYSTEM/ppsspp.ini";
/// What was put for the game being played, and what was there: read once slot starts again.
const PENDING: &str = "Saves/PSP/SYSTEM/floppy-tuned.pending";
/// The numbers of the games the player wants as the others, one a line.
const OFF: &str = "Saves/PSP/SYSTEM/floppy-tuned.off";
const MAX: u64 = 1 << 20;

fn read(path: &Path) -> io::Result<String> {
    String::from_utf8(plain_file::read(path, MAX)?).map_err(io::Error::other)
}

/// The entry of `table` for `rom`. The disc is not opened when there is none to find.
pub fn of(table: &'static [Tuned], rom: &Path) -> Option<&'static Tuned> {
    if table.is_empty() {
        return None;
    }
    let id = match rom.extension().is_some_and(|e| e.eq_ignore_ascii_case("chd")) {
        true => slot_achievements::psp_sfo(rom).ok().and_then(|sfo| crate::psp_disc::id_in(&sfo)),
        false => crate::psp_disc::id(rom).ok().flatten(),
    }?;
    table.iter().find(|tuned| tuned.id.eq_ignore_ascii_case(&id))
}

/// Whether `tuned` is on for its game, `None` when the player's own settings leave it no say.
pub fn on(root: &Path, tuned: &Tuned) -> Option<bool> {
    if root.join(PENDING).exists() || root.join(format!("Saves/PSP/SYSTEM/{}_ppsspp.ini", tuned.id)).exists() {
        return None;
    }
    // ponytail: no settings on the card before the first PSP game: that one plays untuned.
    let (players, floppys) = (read(&root.join(PLAYERS)).ok()?, read(&root.join(FLOPPYS)).ok()?);
    let untouched = tuned.set.iter().all(|(section, key, _)| {
        let now = value(&players, section, key);
        now.is_some() && now == value(&floppys, section, key)
    });
    untouched.then(|| !off(root).iter().any(|id| id == tuned.id))
}

fn off(root: &Path) -> Vec<String> {
    read(&root.join(OFF)).unwrap_or_default().lines().map(|id| id.trim().to_string()).collect()
}

/// The player's choice for one game.
pub fn choose(root: &Path, id: &str, on: bool) -> io::Result<()> {
    let mut ids = match read(&root.join(OFF)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => off(root),
    };
    ids.retain(|other| other != id && !other.is_empty());
    if !on {
        ids.push(id.to_string());
    }
    let text: String = ids.iter().map(|id| format!("{id}\n")).collect();
    atomic_write(&root.join(OFF), text.as_bytes())
}

/// Puts the settings of `cart` in PPSSPP's, if they are on. What was there is written first: a
/// power cut in the game must not leave them to the other games.
pub fn put(root: &Path, table: &'static [Tuned], cart: &Cart) -> io::Result<()> {
    let rom = root.join(&cart.rom);
    let Some(tuned) = of(table, &rom) else {
        return Ok(());
    };
    if on(root, tuned) != Some(true) {
        return Ok(());
    }
    let ini = root.join(PLAYERS);
    let mut text = read(&ini)?;
    let mut note = format!("{}\n", tuned.id);
    for (section, key, to) in tuned.set {
        let was = value(&text, section, key).unwrap_or_default();
        note.push_str(&format!("{section}|{key}|{to}|{was}\n"));
        text = with(&text, section, key, to);
    }
    let pending = root.join(PENDING);
    atomic_write(&pending, note.as_bytes())?;
    atomic_write(&ini, text.as_bytes())?;
    // From here on, another value is the player's doing.
    atomic_write(&pending, format!("{note}put\n").as_bytes())?;
    eprintln!("slot: psp: tuned for {}", tuned.id);
    Ok(())
}

/// Gives PPSSPP back the settings of every game. One the player changed in the game stays as it
/// is, and the game is the player's from then on.
pub fn take_back(root: &Path) -> io::Result<()> {
    let pending = root.join(PENDING);
    let note = match read(&pending) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        note => note?,
    };
    let ini = root.join(PLAYERS);
    let before = match read(&ini) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        text => text?,
    };
    let (mut text, mut changed) = (before.clone(), false);
    for line in note.lines() {
        let [section, key, to, was] = line.split('|').collect::<Vec<_>>()[..] else {
            continue;
        };
        match value(&before, section, key) {
            Some(now) if now == to => text = with(&text, section, key, was),
            Some(_) => changed = true,
            None => {}
        }
    }
    if text != before {
        atomic_write(&ini, text.as_bytes())?;
    }
    if let Some(id) = note.lines().next().filter(|_| changed && note.ends_with("\nput\n")) {
        choose(root, id, false)?;
    }
    std::fs::remove_file(&pending)
}

/// The line of `key` in `[section]`: where it is in `text`, without its end.
fn line(text: &str, section: &str, key: &str) -> Option<(usize, usize)> {
    let (mut at, mut inside) = (0, false);
    for whole in text.split_inclusive('\n') {
        let line = whole.trim_end_matches(['\r', '\n']);
        // PPSSPP starts its file with a mark.
        let said = line.trim_start_matches('\u{feff}').trim();
        if let Some(name) = said.strip_prefix('[').and_then(|name| name.strip_suffix(']')) {
            inside = name == section;
        } else if inside && said.split_once('=').is_some_and(|(k, _)| k.trim() == key) {
            return Some((at, at + line.len()));
        }
        at += whole.len();
    }
    None
}

fn value<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let (from, to) = line(text, section, key)?;
    text[from..to].split_once('=').map(|(_, value)| value.trim())
}

/// `text` with another value for a key it has.
fn with(text: &str, section: &str, key: &str, to: &str) -> String {
    match line(text, section, key) {
        Some((from, end)) => format!("{}{key} = {to}{}", &text[..from], &text[end..]),
        None => text.to_string(),
    }
}

/// What a game gets, if anything, and whether it is on.
type Said = Option<(&'static Tuned, bool)>;

/// What the menu knows of the game in front: its disc and the card are read once, not at each
/// picture.
#[derive(Default)]
pub(crate) struct Front(std::cell::RefCell<Option<(PathBuf, Said)>>);

impl Front {
    pub fn get(&self, root: &Path, table: &'static [Tuned], cart: &Cart) -> Said {
        if table.is_empty() || cart.platform != Platform::Psp {
            return None;
        }
        let rom = root.join(&cart.rom);
        let mut known = self.0.borrow_mut();
        if let Some((of, said)) = known.as_ref() {
            if *of == rom {
                return *said;
            }
        }
        let said = of(table, &rom).and_then(|tuned| Some((tuned, on(root, tuned)?)));
        *known = Some((rom, said));
        said
    }

    pub fn forget(&self) {
        *self.0.borrow_mut() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up game: no real one has this number.
    static MADE: [Tuned; 1] = [Tuned {
        id: "TEST00001",
        why: "a test",
        set: &[("Graphics", "FrameSkip", "2"), ("CPU", "CPUSpeed", "222")],
    }];
    const INI: &str = "\u{feff}[General]\r\nFrameSkip = 7\r\n[CPU]\r\nCPUSpeed = 0\r\n[Graphics]\r\nFrameSkip = 1\r\nAutoFrameSkip = True\r\n";

    fn card() -> (tempfile::TempDir, Cart) {
        let d = tempfile::tempdir().unwrap();
        for file in [PLAYERS, FLOPPYS] {
            std::fs::create_dir_all(d.path().join(file).parent().unwrap()).unwrap();
            std::fs::write(d.path().join(file), INI).unwrap();
        }
        let games = d.path().join("Games/PSP");
        std::fs::create_dir_all(&games).unwrap();
        let sfo = crate::save_choice::sfo::tests::sfo(&[("DISC_ID", b"TEST00001\0")]);
        std::fs::write(games.join("Any name.iso"), crate::psp_disc::tests::iso(&sfo)).unwrap();
        let cart = slot_store::scan(d.path()).unwrap().into_iter().find(|c| c.platform == Platform::Psp);
        (d, cart.unwrap())
    }

    fn ini(d: &tempfile::TempDir) -> String {
        std::fs::read_to_string(d.path().join(PLAYERS)).unwrap()
    }

    #[test]
    fn the_shipped_table_says_why_and_holds_what_the_note_can() {
        for tuned in SHIPPED {
            assert!(tuned.id.len() == 9 && !tuned.why.is_empty() && !tuned.set.is_empty(), "{}", tuned.id);
            for (section, key, to) in tuned.set {
                assert!(![*section, *key, *to].concat().contains(['|', '\n', '=']), "{}", tuned.id);
            }
        }
    }

    #[test]
    fn a_game_is_tuned_while_it_plays_and_nothing_else_moves() {
        let (d, cart) = card();
        put(d.path(), &MADE, &cart).unwrap();
        let want = INI.replace("CPUSpeed = 0", "CPUSpeed = 222").replace("FrameSkip = 1", "FrameSkip = 2");
        assert_eq!(ini(&d), want);
        assert_eq!(on(d.path(), &MADE[0]), None, "put twice, what was there would be lost");
        take_back(d.path()).unwrap();
        assert_eq!(ini(&d), INI);
        assert_eq!(on(d.path(), &MADE[0]), Some(true));
        assert!(!d.path().join(PENDING).exists());
    }

    #[test]
    fn the_players_choice_is_never_written_over() {
        let chosen = INI.replace("FrameSkip = 1", "FrameSkip = 0");
        let (d, cart) = card();
        std::fs::write(d.path().join(PLAYERS), &chosen).unwrap();
        put(d.path(), &MADE, &cart).unwrap();
        assert_eq!(ini(&d), chosen, "a setting of every game");

        let (d, cart) = card();
        std::fs::write(d.path().join("Saves/PSP/SYSTEM/TEST00001_ppsspp.ini"), "").unwrap();
        put(d.path(), &MADE, &cart).unwrap();
        assert_eq!(ini(&d), INI, "PPSSPP's own settings for the game");

        let (d, cart) = card();
        choose(d.path(), "TEST00001", false).unwrap();
        put(d.path(), &MADE, &cart).unwrap();
        assert_eq!(ini(&d), INI, "turned off in Floppy");
        choose(d.path(), "TEST00001", true).unwrap();
        assert_eq!(on(d.path(), &MADE[0]), Some(true));
    }

    #[test]
    fn a_setting_changed_in_the_game_stays_even_back_to_the_shipped_one() {
        for (now, then) in [("FrameSkip = 3", "FrameSkip = 3"), ("FrameSkip = 1", "FrameSkip = 1")] {
            let (d, cart) = card();
            put(d.path(), &MADE, &cart).unwrap();
            std::fs::write(d.path().join(PLAYERS), ini(&d).replace("FrameSkip = 2", now)).unwrap();
            take_back(d.path()).unwrap();
            assert_eq!(ini(&d), INI.replace("FrameSkip = 1", then));
            put(d.path(), &MADE, &cart).unwrap();
            assert_eq!(ini(&d), INI.replace("FrameSkip = 1", then), "tuned again over the player's {now}");
        }
    }

    #[test]
    fn a_power_cut_before_the_settings_were_put_is_no_choice() {
        let (d, _) = card();
        std::fs::write(d.path().join(PENDING), "TEST00001\nGraphics|FrameSkip|2|1\n").unwrap();
        take_back(d.path()).unwrap();
        assert_eq!(ini(&d), INI);
        assert_eq!(on(d.path(), &MADE[0]), Some(true));
    }

    #[test]
    fn another_game_and_settings_not_on_the_card_are_left_alone() {
        static OTHER: [Tuned; 1] = [Tuned { id: "TEST00002", why: "a test", set: &[("Graphics", "FrameSkip", "2")] }];
        let (d, cart) = card();
        put(d.path(), &OTHER, &cart).unwrap();
        assert_eq!(ini(&d), INI);
        std::fs::remove_file(d.path().join(PLAYERS)).unwrap();
        put(d.path(), &MADE, &cart).unwrap();
        assert!(!d.path().join(PLAYERS).exists() && !d.path().join(PENDING).exists());
    }
}
