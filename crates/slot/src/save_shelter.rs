//! Where the saves the card would not take wait off the card, so a power off or a pulled card
//! does not lose them: one file each, written only when what it holds changes, taken away once
//! the card has the save. Bounded, and a save is never dropped to make room.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sha2::{Digest, Sha256};
use slot_store::{atomic_write, Core, Platform};

use crate::save_backup;
use crate::server::space::space;
use crate::sync::proto;

pub type Print = [u8; 32];

pub fn print(bytes: &[u8]) -> Print {
    Sha256::digest(bytes).into()
}

/// All it may hold, and how much of that for resume states: they never crowd a save out.
const MAX: u64 = 16 << 20;
const MAX_STATES: u64 = 12 << 20;
/// Left free beside it for the rest of the system.
const RESERVE: u64 = 4 << 20;

const MAGIC: &str = "slot-save 1 ";
const EXT: &str = "save";
/// The last file that did not read back, for whoever comes looking.
const DAMAGED: &str = "damaged";
const CARD_ID: &str = "Config/card-id.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Sav,
    /// The resume state of one core.
    Resume(Core),
    /// A save that gave way to the card's, to be copied to `Backups/saves`.
    Aside,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub kind: Kind,
    pub platform: Platform,
    pub stem: String,
    /// The save the card had when it refused this one; `None` when that is not known.
    pub was: Option<Option<Print>>,
    /// Cores whose resume state on the card is older than this save.
    pub ahead: Vec<Core>,
    pub bytes: Arc<Vec<u8>>,
}

/// The folder, and whether what it holds outlives a power off.
#[derive(Clone, Debug)]
pub struct Place {
    pub dir: PathBuf,
    pub lasting: bool,
}

impl Place {
    pub fn at(dir: PathBuf) -> Self {
        let lasting = lasting(&dir);
        Place { dir, lasting }
    }
}

struct OnDisk {
    head: String,
    bytes: Arc<Vec<u8>>,
}

pub struct Shelter {
    dir: PathBuf,
    /// `None` when nothing kept here would be found again: no identity for the card, or a
    /// folder that is itself in memory.
    card: Option<String>,
    ours: BTreeMap<String, OnDisk>,
    /// Bytes taken by what waits for other cards: saves, resume states.
    others: (u64, u64),
}

#[derive(Default)]
pub struct Opened {
    /// What waits for this card.
    pub kept: Vec<Kept>,
    /// Something is there that could not be read: the name of its game's file when it says.
    pub unread: Option<Option<String>>,
}

impl Shelter {
    pub fn open(place: &Place, root: &Path) -> (Shelter, Opened) {
        let dir = place.dir.as_path();
        let mut out = Opened::default();
        let card = card_id(root)
            .map_err(|e| eprintln!("slot: shelter: {CARD_ID}: {e}"))
            .ok()
            .filter(|_| place.lasting);
        let mut shelter = Shelter {
            dir: dir.to_owned(),
            card,
            ours: BTreeMap::new(),
            others: (0, 0),
        };
        slot_store::sweep_temps(dir);
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return (shelter, out),
            Err(e) => {
                eprintln!("slot: shelter: {}: {e}", dir.display());
                out.unread = Some(None);
                return (shelter, out);
            }
        };
        for entry in entries {
            let path = match entry {
                Ok(entry) => entry.path(),
                Err(e) => {
                    eprintln!("slot: shelter: {}: {e}", dir.display());
                    out.unread.get_or_insert(None);
                    continue;
                }
            };
            if path.extension().is_some_and(|e| e == EXT) {
                shelter.take_in(&path, root, &mut out);
            }
        }
        (shelter, out)
    }

    fn take_in(&mut self, path: &Path, root: &Path, out: &mut Opened) {
        let file = match std::fs::read(path) {
            Ok(file) => file,
            Err(e) => {
                eprintln!("slot: shelter: {}: {e}", path.display());
                out.unread.get_or_insert(None);
                return;
            }
        };
        let Some((card, copied, kept)) = parse(&file) else {
            eprintln!("slot: shelter: {}: damaged, set aside", path.display());
            out.unread = Some(said_name(&file).or(out.unread.take().flatten()));
            if let Err(e) = std::fs::rename(path, self.dir.join(DAMAGED)) {
                eprintln!("slot: shelter: {}: {e}", path.display());
            }
            return;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if self.card.as_ref() == Some(&card) {
            let on_disk = OnDisk {
                head: head(&card, &[], &kept),
                bytes: kept.bytes.clone(),
            };
            self.ours.insert(name.into_owned(), on_disk);
            out.kept.push(kept);
            return;
        }
        let what = sav_name(&kept);
        eprintln!("slot: shelter: {what}: waits for another card");
        match kept.kind {
            Kind::Resume(_) => self.others.1 += kept.bytes.len() as u64,
            _ => self.others.0 += kept.bytes.len() as u64,
        }
        let Some(here) = self.card.clone() else {
            out.unread.get_or_insert(Some(sav_file(&kept)));
            return;
        };
        if matches!(kept.kind, Kind::Resume(_)) || copied.contains(&here) {
            return;
        }
        // That card may never come back: this one gets a copy, once.
        let noted = save_backup::store(root, &what, &kept.bytes).and_then(|()| {
            let copied = [copied, vec![here]].concat();
            atomic_write(path, &whole(&head(&card, &copied, &kept), &kept.bytes))
        });
        if let Err(e) = noted {
            eprintln!("slot: shelter: {what}: not copied to this card: {e}");
        }
    }

    /// Makes what is kept for this card be `all`. Whether each is safe there.
    pub fn keep(&mut self, all: &[Kept]) -> Vec<bool> {
        let Some(card) = self.card.clone() else {
            return vec![false; all.len()];
        };
        if all.is_empty() && self.ours.is_empty() {
            return Vec::new();
        }
        let names: Vec<_> = all.iter().map(|k| name_of(&card, k)).collect();
        let mut safe = vec![false; all.len()];
        let (mut saves, mut states) = self.others;
        let is_state = |k: &Kept| matches!(k.kind, Kind::Resume(_));
        let order = (0..all.len()).filter(|i| !is_state(&all[*i]));
        for i in order.chain((0..all.len()).filter(|i| is_state(&all[*i]))) {
            let (kept, len) = (&all[i], all[i].bytes.len() as u64);
            let fits =
                saves + states + len <= MAX && (!is_state(kept) || states + len <= MAX_STATES);
            let written = match fits {
                true => self.write(&names[i], &card, kept),
                false => Err(Error::new(ErrorKind::StorageFull, "no room left for it")),
            };
            match written {
                Ok(()) => {
                    safe[i] = true;
                    match is_state(kept) {
                        true => states += len,
                        false => saves += len,
                    }
                }
                Err(e) => eprintln!("slot: shelter: {}: {e}", sav_name(kept)),
            }
        }
        // One that changed its name here and found no room keeps the file it had.
        let unsafe_bytes = |file: &OnDisk| {
            (0..all.len()).any(|i| !safe[i] && Arc::ptr_eq(&all[i].bytes, &file.bytes))
        };
        let gone: Vec<_> = self
            .ours
            .iter()
            .filter(|(name, file)| !names.contains(*name) && !unsafe_bytes(file))
            .map(|(name, _)| name.clone())
            .collect();
        for name in gone {
            self.remove(&name);
        }
        safe
    }

    fn write(&mut self, name: &str, card: &str, kept: &Kept) -> Result<()> {
        let head = head(card, &[], kept);
        let same = |f: &OnDisk| {
            f.head == head && (Arc::ptr_eq(&f.bytes, &kept.bytes) || f.bytes == kept.bytes)
        };
        if self.ours.get(name).is_some_and(same) {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let file = whole(&head, &kept.bytes);
        let mut written = self.write_file(name, &file);
        if written.is_err() && !matches!(kept.kind, Kind::Resume(_)) && self.drop_states() {
            written = self.write_file(name, &file);
        }
        written?;
        let bytes = kept.bytes.clone();
        self.ours.insert(name.to_owned(), OnDisk { head, bytes });
        Ok(())
    }

    fn write_file(&self, name: &str, file: &[u8]) -> Result<()> {
        let room = space(&self.dir).without(RESERVE);
        if room.is_some_and(|room| room < file.len() as u64) {
            return Err(ErrorKind::StorageFull.into());
        }
        atomic_write(&self.dir.join(name), file)
    }

    /// This card's resume states leave their room to a save. Whether there were any.
    fn drop_states(&mut self) -> bool {
        let states: Vec<_> = self
            .ours
            .iter()
            .filter(|(_, f)| f.head.contains("\nkind resume\n"))
            .map(|(name, _)| name.clone())
            .collect();
        states.iter().filter(|name| self.remove(name)).count() > 0
    }

    fn remove(&mut self, name: &str) -> bool {
        match std::fs::remove_file(self.dir.join(name)) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                eprintln!("slot: shelter: {name}: {e}");
                return false;
            }
            _ => {}
        }
        self.ours.remove(name);
        true
    }
}

fn sav_name(kept: &Kept) -> String {
    crate::persist::sav_name(kept.platform, &kept.stem)
}

fn sav_file(kept: &Kept) -> String {
    format!("{}.sav", kept.stem)
}

/// The same file for the same thing, so the newest takes the place of the one before.
fn name_of(card: &str, kept: &Kept) -> String {
    let (kind, core) = kind_words(kept.kind);
    let mut of = Sha256::new();
    for part in [card, kind, core, kept.platform.dir_name(), &kept.stem] {
        of.update(part.as_bytes());
        of.update([0]);
    }
    if kept.kind == Kind::Aside {
        of.update(print(&kept.bytes));
    }
    format!("{}.{EXT}", &proto::hex(&of.finalize())[..32])
}

fn kind_words(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Sav => ("sav", "-"),
        Kind::Resume(core) => ("resume", core.as_str()),
        Kind::Aside => ("aside", "-"),
    }
}

fn head(card: &str, copied: &[String], kept: &Kept) -> String {
    let (kind, core) = kind_words(kept.kind);
    let was = match &kept.was {
        None => "unknown".to_owned(),
        Some(None) => "none".to_owned(),
        Some(Some(print)) => proto::hex(print),
    };
    let ahead: Vec<_> = kept.ahead.iter().map(|c| c.as_str()).collect();
    format!(
        "card {card}\ncopied {}\nkind {kind}\ncore {core}\nsystem {}\nwas {was}\nahead {}\nsize {}\nstem {}\n",
        copied.join(","),
        kept.platform.dir_name(),
        ahead.join(","),
        kept.bytes.len(),
        kept.stem,
    )
}

fn whole(head: &str, bytes: &[u8]) -> Vec<u8> {
    let mut of = Sha256::new();
    of.update(head.as_bytes());
    of.update(bytes);
    let mut out = format!("{MAGIC}{}\n{head}", proto::hex(&of.finalize())).into_bytes();
    out.extend_from_slice(bytes);
    out
}

/// The card it is for, the cards that got a copy, and what it is. `None` when damaged.
fn parse(file: &[u8]) -> Option<(String, Vec<String>, Kept)> {
    let rest = file.strip_prefix(MAGIC.as_bytes())?;
    let (sum, rest) = (rest.get(..64)?, rest.get(65..)?);
    if proto::hex(&print(rest)).as_bytes() != sum {
        return None;
    }
    let mut at = rest;
    let mut field = |key: &str| {
        let end = at.iter().position(|b| *b == b'\n')?;
        let line = std::str::from_utf8(&at[..end]).ok()?;
        at = &at[end + 1..];
        line.strip_prefix(key)?.strip_prefix(' ')
    };
    let words = |s: &str| -> Vec<String> {
        s.split(',')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let card = field("card")?.to_owned();
    let copied = words(field("copied")?);
    let (kind, core) = (field("kind")?, field("core")?);
    let kind = match kind {
        "sav" => Kind::Sav,
        "resume" => Kind::Resume(Core::parse(core)?),
        "aside" => Kind::Aside,
        _ => return None,
    };
    let system = field("system")?;
    let platform = Platform::ALL.into_iter().find(|p| p.dir_name() == system)?;
    let was = match field("was")? {
        "unknown" => None,
        "none" => Some(None),
        hex => Some(Some(proto::unhex(hex)?.try_into().ok()?)),
    };
    let ahead = words(field("ahead")?);
    let ahead = ahead.iter().filter_map(|c| Core::parse(c)).collect();
    let size: usize = field("size")?.parse().ok()?;
    let (stem, bytes) = at.split_at_checked(at.len().checked_sub(size)?)?;
    let stem = stem.strip_prefix(b"stem ")?.strip_suffix(b"\n")?;
    let kept = Kept {
        kind,
        platform,
        stem: String::from_utf8(stem.to_vec()).ok()?,
        was,
        ahead,
        bytes: Arc::new(bytes.to_vec()),
    };
    Some((card, copied, kept))
}

/// The game a damaged file still names.
fn said_name(file: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&file[..file.len().min(2048)]).into_owned();
    let stem = head.lines().find_map(|l| l.strip_prefix("stem "))?;
    (!stem.is_empty() && !stem.contains(char::REPLACEMENT_CHARACTER)).then(|| format!("{stem}.sav"))
}

/// Which card this is, drawn the first time it is seen.
fn card_id(root: &Path) -> Result<String> {
    let path = root.join(CARD_ID);
    match std::fs::read_to_string(&path) {
        Ok(id) => {
            let id = id.trim();
            let good =
                !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit());
            if good {
                return Ok(id.to_owned());
            }
            eprintln!("slot: shelter: {CARD_ID}: not an identity, drawn again");
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let id = proto::hex(&proto::random::<16>());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    atomic_write(&path, id.as_bytes())?;
    Ok(id)
}

/// False when `dir` is in memory: BaseOS puts a tmpfs there when its partition does not mount.
#[cfg(target_os = "linux")]
fn lasting(dir: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let there = dir.ancestors().find(|d| d.exists()).unwrap_or(dir);
    let Ok(path) = std::ffi::CString::new(there.as_os_str().as_bytes()) else {
        return false;
    };
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut st) } != 0 {
        return true;
    }
    // TMPFS_MAGIC, as a literal: the type of `f_type` changes with the target.
    let in_memory = st.f_type == 0x0102_1994;
    if in_memory {
        eprintln!("slot: shelter: {}: in memory, not used", there.display());
    }
    !in_memory
}

#[cfg(not(target_os = "linux"))]
fn lasting(_dir: &Path) -> bool {
    true
}
