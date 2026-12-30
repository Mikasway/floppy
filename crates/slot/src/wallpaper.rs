use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::rng::Rng;

pub struct LoadedWallpaper {
    pub name: String,
    pub size: (u32, u32),
    pub rgba: Vec<u8>,
    pub cover: bool,
}

/// How a picture is made to its size.
#[derive(Clone, Copy, PartialEq)]
enum Made {
    Wallpaper,
    Cover,
    /// Whole, on paper: its size is its own.
    Poster,
}

struct LoadRequest {
    root: PathBuf,
    name: String,
    size: (u32, u32),
    made: Made,
}

pub(crate) fn load(root: &Path, name: &str, size: (u32, u32)) -> Option<Vec<u8>> {
    let (width, height) = size;
    let wallpapers = root.join("Wallpapers");
    let variant = wallpapers
        .join("Formats")
        .join(format!("{width}x{height}"))
        .join(name);
    slot_ui::wallpaper_face(&variant, width, height)
        .or_else(|| slot_ui::wallpaper_face(&wallpapers.join(name), width, height))
}

pub struct WallpaperLoader {
    requests: Sender<LoadRequest>,
    loaded: Receiver<LoadedWallpaper>,
}

impl WallpaperLoader {
    pub fn spawn() -> Self {
        let (requests, inbox) = mpsc::channel::<LoadRequest>();
        let (outbox, loaded) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("slot-wallpaper".into())
            .spawn(move || {
                while let Ok(req) = inbox.recv() {
                    let file = req.root.join("Wallpapers").join(&req.name);
                    let picture = match req.made {
                        Made::Cover => slot_ui::collection_cover(&file, req.size.0, req.size.1).map(|p| (p, req.size)),
                        Made::Wallpaper => load(&req.root, &req.name, req.size).map(|p| (p, req.size)),
                        Made::Poster => slot_ui::crate_poster_face(&file).map(|f| (f.rgba, (f.w, f.h))),
                    };
                    let Some((rgba, size)) = picture else {
                        continue;
                    };
                    let done = LoadedWallpaper {
                        name: req.name,
                        size,
                        rgba,
                        cover: req.made == Made::Cover,
                    };
                    if outbox.send(done).is_err() {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            eprintln!("slot: wallpaper: worker thread failed to start: {e}");
        }
        WallpaperLoader { requests, loaded }
    }

    pub fn request(&self, root: &Path, name: &str, size: (u32, u32)) {
        self.request_image(root, name, size, Made::Wallpaper);
    }

    /// The picture as the poster of a crate, at the size that comes with it.
    pub fn request_poster(&self, root: &Path, name: &str) {
        self.request_image(root, name, (0, 0), Made::Poster);
    }

    pub fn request_cover(&self, root: &Path, name: &str, size: (u32, u32)) {
        let file_name = name.strip_prefix("Collections/").unwrap_or(name);
        if !file_name.contains(['/', '\\'])
            && Path::new(file_name).file_name().is_some_and(|file| file == file_name)
        {
            self.request_image(root, name, size, Made::Cover);
        }
    }

    fn request_image(&self, root: &Path, name: &str, size: (u32, u32), made: Made) {
        let _ = self.requests.send(LoadRequest {
            root: root.to_path_buf(),
            name: name.to_owned(),
            size,
            made,
        });
    }

    pub fn take(&self) -> Option<LoadedWallpaper> {
        self.loaded.try_recv().ok()
    }
}

/// Floppy's own wallpaper: where a new card starts.
pub const FLOPPY_FILE: &str = "Floppy.png";
/// slot's wooden desk, and the desk blurred.
pub const DESK_FILE: &str = "Bureau.png";
pub const DESK_BLUR_FILE: &str = "Bureau flou.png";
pub(crate) const H700_DEFAULT_FILE: &str = FLOPPY_FILE;

const H700_NAMES: [&str; 9] = [
    "Retro Game Corps.png",
    H700_DEFAULT_FILE,
    "TechDweeb.png",
    "Cosmos.png",
    "Crépuscule.png",
    "Désert.png",
    "Forêt.png",
    "Montagnes.png",
    "Ville la nuit.png",
];
const H700_FORMATS: [&str; 3] = ["640x480", "720x480", "720x720"];

/// The collection art Floppy ships, copied once to the card.
const COLLECTION_ART: [&str; 3] = ["Castlevania.png", "Mario.png", "The Legend of Zelda.png"];
/// A shipped collection picture is a 720 x 480 PNG, far below this.
const COLLECTION_ART_BOUND: u64 = 8 << 20;

/// Copies the collection art, both as shelf art and as selectable wallpapers. A name missing
/// from System/ is skipped; a picture already on the card keeps its own. Returns true only when
/// all three were there, so the caller records it once and a partial System/ is tried again.
pub(crate) fn give_collection_art(root: &Path) -> std::io::Result<bool> {
    let source = root.join("System/Wallpapers/Collections");
    if !source.try_exists()? {
        return Ok(false);
    }
    let library = root.join("Wallpapers");
    let collections = library.join("Collections");
    std::fs::create_dir_all(&collections)?;
    let mut whole = true;
    for name in COLLECTION_ART {
        let from = source.join(name);
        if !from.try_exists()? {
            whole = false;
            continue;
        }
        let art = slot_ui::plain_file::read(&from, COLLECTION_ART_BOUND)?;
        for dir in [&library, &collections] {
            let target = dir.join(name);
            if !target.try_exists()? {
                slot_store::atomic_write(&target, &art)?;
            }
        }
    }
    Ok(whole)
}

/// A release replaces System/, so the collection travels there and is copied into the
/// player's wallpaper library once. A custom image with the same name keeps its own crops.
pub(crate) fn give_h700(root: &Path) -> std::io::Result<bool> {
    let source = root.join("System/Wallpapers");
    if !source.try_exists()? {
        return Ok(false);
    }
    let library = root.join("Wallpapers");
    retire_game_boy_corner(root, &library)?;
    refresh_techdweeb(&source, &library)?;
    let marker = root.join("Config/h700-wallpapers-v2");
    if marker.is_file() {
        return Ok(true);
    }

    for format in H700_FORMATS {
        std::fs::create_dir_all(library.join("Formats").join(format))?;
    }
    for name in H700_NAMES {
        let base = library.join(name);
        let original = std::fs::read(source.join(name))?;
        if base.try_exists()? {
            if !std::fs::metadata(&base)?.is_file() || std::fs::read(&base)? != original {
                continue;
            }
        } else {
            slot_store::atomic_write(&base, &original)?;
        }
        for format in H700_FORMATS {
            let relative = Path::new("Formats").join(format).join(name);
            let target = library.join(&relative);
            let packaged = source.join(relative);
            if packaged.is_file() && !target.try_exists()? {
                slot_store::atomic_write(&target, &std::fs::read(packaged)?)?;
            }
        }
    }
    let archive = root.join("Backups/anciens-decor-floppy");
    for (name, hash) in [
        ("Salle de jeux SNES.png", "8067b0ac05863fe6d52e4a3869e5a9bb7a2d60c9a52df3298a152088d4db1602"),
        ("Salon CRT.png", "e8fa64a41bd8d22285ef8593165590f0ad8ae86b596df311e430b765d1980d14"),
        ("Arcade de quartier.png", "c73ad6660d058ef1b33b10588a31965e708b9df1a8de685ea3945b7291de6539"),
    ] {
        let path = library.join(name);
        if let Ok(bytes) = std::fs::read(&path) {
            if format!("{:x}", Sha256::digest(bytes)) == hash {
                std::fs::create_dir_all(&archive)?;
                let backup = archive.join(name);
                if !backup.exists() {
                    std::fs::rename(path, backup)?;
                }
            }
        }
    }
    slot_store::atomic_write(&marker, b"1\n")?;
    Ok(true)
}

pub(crate) const GAME_BOY_CORNER: &str = "Coin portables Game Boy.png";

fn retire_game_boy_corner(root: &Path, library: &Path) -> std::io::Result<()> {
    let archive = root.join("Backups/anciens-decor-floppy");
    for (directory, size, hash) in [
        ("", 170508, "7fca1ddb5cb963fb1a1b64aae729da31e8091c1b0b8dc4193f3f0f3f6960c428"),
        ("Formats/640x480", 164915, "69b3169b99a2d4f36d4a9a7ca46f6f6f2f28e05f3479015b3e7a87bfa45fc275"),
        ("Formats/720x480", 111680, "2d6a7c9eb5b83981d1a643a02ab71a47a58e254020268d013d937726be3fb829"),
        ("Formats/720x720", 170374, "70735bc6a74436f90a29d2db8589cdb1b1e63851304084b229e7d3dfc65b5ee7"),
    ] {
        let relative = Path::new(directory).join(GAME_BOY_CORNER);
        let path = library.join(&relative);
        let backup = archive.join(relative);
        if matches_original(&path, size, hash)? && !backup.try_exists()? {
            std::fs::create_dir_all(archive.join(directory))?;
            std::fs::rename(path, backup)?;
        }
    }
    Ok(())
}

fn refresh_techdweeb(source: &Path, library: &Path) -> std::io::Result<()> {
    const BASE: &str = "TechDweeb.png";
    const OLD_BASE: (u64, &str) = (
        216930,
        "f466f23514dcd3bfba2ca8803f15012497560bb66ca655d82a083ff710c29fa0",
    );
    const VARIANTS: [(&str, u64, &str); 3] = [
        ("640x480", 246114, "bdaa1b61c6505ecc7fc5a647aace313520463f71edd9ba43b8d9d124c59118bb"),
        ("720x480", 129783, "834f7ed7a2ceaf4e7e59a4a86e9ea8bd837f9394e3e41520c1dfbf27aeab10f8"),
        ("720x720", 199070, "83ca0fcae6f9713e2fadafbd61ee53c1aa580d8d4f178a5d4882662638fe4846"),
    ];
    let base = library.join(BASE);
    if matches_original(&base, OLD_BASE.0, OLD_BASE.1)? {
        for (format, size, hash) in VARIANTS {
            let relative = Path::new("Formats").join(format).join(BASE);
            let variant = library.join(&relative);
            if matches_original(&variant, size, hash)? {
                slot_store::atomic_write(&variant, &std::fs::read(source.join(relative))?)?;
            }
        }
        // Write the base last so an interrupted update can finish the remaining variants.
        slot_store::atomic_write(&base, &std::fs::read(source.join(BASE))?)?;
    }
    Ok(())
}

/// The desk's names before Floppy, and what each became.
const SLOT_NAMES: [(&str, &str); 2] = [("Slot.png", DESK_FILE), ("Slot Blur.png", DESK_BLUR_FILE)];

pub fn give(root: &Path) -> std::io::Result<()> {
    give_files(
        root,
        [
            (FLOPPY_FILE, slot_ui::FLOPPY_WALLPAPER_PNG),
            (DESK_FILE, slot_ui::SLOT_WALLPAPER_PNG),
            (DESK_BLUR_FILE, slot_ui::SLOT_BLUR_WALLPAPER_PNG),
        ],
    )
}

/// A card from before Floppy holds the desk as Slot.png and Slot Blur.png. Each one still
/// exactly as slot gave it takes its new name (one the player changed, or a name already
/// taken, is left alone), and Floppy's own wallpaper joins them. Gives back the renames, so
/// the pick can follow; there are none on every later boot.
pub fn rename_slot_files(root: &Path) -> Vec<(&'static str, &'static str)> {
    let dir = root.join("Wallpapers");
    let mut done = Vec::new();
    for ((old, new), bytes) in SLOT_NAMES.into_iter().zip([
        slot_ui::SLOT_WALLPAPER_PNG,
        slot_ui::SLOT_BLUR_WALLPAPER_PNG,
    ]) {
        let from = dir.join(old);
        let to = dir.join(new);
        let untouched = std::fs::metadata(&from).is_ok_and(|m| m.len() == bytes.len() as u64)
            && std::fs::read(&from).is_ok_and(|b| b == bytes);
        if untouched && !to.exists() {
            match std::fs::rename(&from, &to) {
                Ok(()) => done.push((old, new)),
                Err(e) => eprintln!("slot: wallpaper {old}: {e}"),
            }
        }
    }
    let floppy = dir.join(FLOPPY_FILE);
    if !done.is_empty() && !floppy.exists() {
        if let Err(e) = slot_store::atomic_write(&floppy, slot_ui::FLOPPY_WALLPAPER_PNG) {
            eprintln!("slot: wallpaper {FLOPPY_FILE}: {e}");
        }
    }
    done
}

/// The pixel-art wallpapers, written once: an update only refreshes System/, so they travel
/// inside slot. One already on the card is left as it is.
pub fn give_pixel(root: &Path) -> std::io::Result<()> {
    give_files(root, slot_ui::PIXEL_WALLPAPERS)
}

/// Existing Floppy cards get the new palettes once, even if they already received the landscapes.
pub fn give_palettes(root: &Path) -> std::io::Result<()> {
    let marker = root.join("Config/retro-palettes-v1");
    if marker.is_file() {
        return Ok(());
    }
    give_files(root, slot_ui::RETRO_PALETTES)?;
    slot_store::atomic_write(&marker, b"1\n")
}

fn give_files(
    root: &Path,
    wallpapers: impl IntoIterator<Item = (&'static str, &'static [u8])>,
) -> std::io::Result<()> {
    let dir = root.join("Wallpapers");
    std::fs::create_dir_all(&dir)?;
    for (name, bytes) in wallpapers {
        let path = dir.join(name);
        if !path.exists() {
            slot_store::atomic_write(&path, bytes)?;
        }
    }
    Ok(())
}

// Size and SHA-256 of the original artwork shipped with Floppy 3.0.0.
// Check the size first so we don't read user images of unrelated sizes on every boot.
const ORIGINAL_WALLPAPERS: [(&str, u64, &str); 7] = [
    (
        "Floppy.png",
        7045,
        "4069b41336e8ecc9ecbb625492cb2cd610a446803386c12b15db69e24836a5cf",
    ),
    (
        "Cosmos.png",
        8832,
        "89d38659fa6db6a7dd8f8fb58b316966452118d86b94d01d990dff3dbaee8a80",
    ),
    (
        "Crépuscule.png",
        6752,
        "2c0ce1de635b3b11dbf6b34133dadf8da607e250139d5a4b3657f047ab64749e",
    ),
    (
        "Désert.png",
        6657,
        "c337df3420b0828f1428075c7fee4a4145dadcfbc4a7aab61acb8d2494f359f9",
    ),
    (
        "Forêt.png",
        7958,
        "9b0c93c146148fbf3a5f7fe9b1c14fe01cedcd1fd517f02dce1a1ac961fa36a0",
    ),
    (
        "Montagnes.png",
        7576,
        "05e8f169c3934ffa3fd390babccc41741ce74d0d5f2171d5595fe1ee9234b686",
    ),
    (
        "Ville la nuit.png",
        7617,
        "43b6f64710c4c887292b69328177d3924249981705e6c74d3e11486eb6f70ad4",
    ),
];

/// Update factory artwork in place so the current selection and shuffle history still apply.
pub fn refresh_built_in(root: &Path) {
    let dir = root.join("Wallpapers");
    let current = [(FLOPPY_FILE, slot_ui::FLOPPY_WALLPAPER_PNG)]
        .into_iter()
        .chain(slot_ui::PIXEL_WALLPAPERS);
    for (name, bytes) in current {
        let Some((_, size, hash)) = ORIGINAL_WALLPAPERS.iter().find(|(old, _, _)| *old == name)
        else {
            continue;
        };
        if let Err(e) = refresh_original(&dir.join(name), *size, hash, bytes) {
            eprintln!("slot: wallpaper {name}: {e}");
        }
    }
}

fn refresh_original(path: &Path, size: u64, hash: &str, bytes: &[u8]) -> std::io::Result<()> {
    if matches_original(path, size, hash)? {
        slot_store::atomic_write(path, bytes)?;
    }
    Ok(())
}

fn matches_original(path: &Path, size: u64, hash: &str) -> std::io::Result<bool> {
    Ok(std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == size)
        && format!("{:x}", Sha256::digest(std::fs::read(path)?)) == hash)
}

pub fn list(root: &Path) -> Vec<String> {
    let mut files = pngs(&root.join("Wallpapers"));
    files.sort_by_cached_key(|name| (slot_store::order_key(name), name.clone()));
    files
}

/// How long one read of `Wallpapers/` serves the frames before the folder is read again: a
/// wallpaper added or removed shows up at most this late.
pub(crate) const RELIST_AFTER: Duration = Duration::from_secs(2);

/// `list`, for callers that ask every frame: the folder is read again only once the last read
/// is `RELIST_AFTER` old, or for another card.
#[derive(Default)]
pub(crate) struct Listing {
    read: Option<(PathBuf, Instant, Vec<String>)>,
}

impl Listing {
    pub(crate) fn files(&mut self, root: &Path, now: Instant) -> Vec<String> {
        if let Some((card, at, files)) = &self.read {
            let fresh = now
                .checked_duration_since(*at)
                .is_some_and(|age| age < RELIST_AFTER);
            if card == root && fresh {
                return files.clone();
            }
        }
        let files = list(root);
        self.read = Some((root.to_path_buf(), now, files.clone()));
        files
    }
}

pub fn collection_list(root: &Path) -> Vec<String> {
    let mut files = pngs(&root.join("Wallpapers").join("Collections"));
    files.sort();
    files
}

pub fn pick(root: &Path, seed: u64) -> Option<PathBuf> {
    let dir = root.join("Wallpapers");
    let mut files = pngs(&dir);
    if files.is_empty() {
        return None;
    }
    files.sort();
    let mut rng = Rng(seed);
    let path = root.join("Config").join("wallpaper.deck");
    let (mut shown, mut queued) = read_deck(&path);
    shown.retain(|n| files.contains(n));
    queued.retain(|n| files.contains(n));
    for n in &files {
        if !shown.contains(n) && !queued.contains(n) {
            let at = rng.below(queued.len() + 1);
            queued.insert(at, n.clone());
        }
    }
    if queued.is_empty() {
        let last = shown.pop();
        queued = files;
        for i in (1..queued.len()).rev() {
            queued.swap(i, rng.below(i + 1));
        }
        if queued.len() > 1 && last.as_ref() == queued.first() {
            let end = queued.len() - 1;
            queued.swap(0, end);
        }
        shown.clear();
    }
    let next = queued.remove(0);
    shown.push(next.clone());
    if let Err(e) = slot_store::atomic_write(&path, write_deck(&shown, &queued).as_bytes()) {
        eprintln!("slot: wallpaper.deck: {e}");
    }
    Some(dir.join(next))
}

fn pngs(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| !slot_store::is_hidden(p))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")))
        .filter_map(|p| Some(p.file_name()?.to_str()?.to_owned()))
        .collect()
}

fn read_deck(path: &Path) -> (Vec<String>, Vec<String>) {
    let Some(text) = std::fs::read(path)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
    else {
        return (Vec::new(), Vec::new());
    };
    let mut lines = text.lines();
    let Some(shown) = lines.next().and_then(|l| l.parse::<usize>().ok()) else {
        return (Vec::new(), Vec::new());
    };
    let mut order: Vec<String> = lines.map(str::to_owned).collect();
    let queued = order.split_off(shown.min(order.len()));
    (order, queued)
}

fn write_deck(shown: &[String], queued: &[String]) -> String {
    let mut text = format!("{}\n", shown.len());
    for n in shown.iter().chain(queued) {
        text.push_str(n);
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_release_copies_what_it_has_and_asks_again() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let packaged = root.join("System/Wallpapers/Collections");
        assert!(!give_collection_art(root).unwrap(), "nothing to copy yet");
        std::fs::create_dir_all(&packaged).unwrap();
        assert!(!give_collection_art(root).unwrap(), "an empty folder is no copy");
        let names = ["Castlevania.png", "Mario.png", "The Legend of Zelda.png"];
        for name in &names[..2] {
            std::fs::write(packaged.join(name), name).unwrap();
        }
        assert!(!give_collection_art(root).unwrap(), "Zelda is still to come");
        assert_eq!(list(root), &names[..2]);
        std::fs::write(packaged.join(names[2]), names[2]).unwrap();
        assert!(give_collection_art(root).unwrap());
        assert_eq!(list(root), names);
    }

    #[test]
    fn collection_art_is_installed_and_keeps_custom_wallpapers() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let packaged = root.join("System/Wallpapers/Collections");
        let library = root.join("Wallpapers");
        let shelves = library.join("Collections");
        std::fs::create_dir_all(&packaged).unwrap();
        std::fs::create_dir_all(&shelves).unwrap();
        let names = ["Castlevania.png", "Mario.png", "The Legend of Zelda.png"];
        for name in names {
            std::fs::write(packaged.join(name), name).unwrap();
        }
        let custom = shelves.join("Mario.png");
        std::fs::write(&custom, b"custom").unwrap();

        assert!(give_collection_art(root).unwrap());
        assert_eq!(list(root), names);
        assert_eq!(collection_list(root), names);
        assert_eq!(std::fs::read(&custom).unwrap(), b"custom");
        assert_eq!(
            std::fs::read(library.join("Mario.png")).unwrap(),
            b"Mario.png"
        );
    }

    #[test]
    fn refreshing_art_only_replaces_the_original_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Floppy.png");
        let old = b"factory art";
        let custom = b"my own art!";
        let new = b"new factory art";
        assert_eq!(old.len(), custom.len());
        let hash = format!("{:x}", Sha256::digest(old));

        refresh_original(&path, old.len() as u64, &hash, new).unwrap();
        assert!(!path.exists());

        std::fs::write(&path, custom).unwrap();
        refresh_original(&path, old.len() as u64, &hash, new).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), custom);

        std::fs::write(&path, old).unwrap();
        refresh_original(&path, old.len() as u64, &hash, new).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), new);
    }

    #[test]
    fn frames_reuse_one_read_of_the_folder_until_it_is_stale() {
        let card = tempfile::tempdir().unwrap();
        let dir = card.path().join("Wallpapers");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"").unwrap();
        let mut listing = Listing::default();
        let start = Instant::now();
        assert_eq!(listing.files(card.path(), start), ["a.png"]);

        std::fs::write(dir.join("b.png"), b"").unwrap();
        std::fs::remove_file(dir.join("a.png")).unwrap();
        for frame in 1..120u32 {
            let now = start + RELIST_AFTER * frame / 120;
            assert_eq!(
                listing.files(card.path(), now),
                ["a.png"],
                "frame {frame} read the folder again"
            );
        }
        assert_eq!(listing.files(card.path(), start + RELIST_AFTER), ["b.png"]);
    }
}
