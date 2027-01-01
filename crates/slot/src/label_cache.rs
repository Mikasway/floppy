use std::collections::HashMap;
use std::hash::{DefaultHasher, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use slot_store::{Cart, Platform};
use slot_ui::label_size;

const DIR: &str = "Cache/Labels";
const EXT: &str = "lz4";
const OLD_EXT: &str = "rgba";
const LANCZOS_DIR: &str = "Lanczos3";
const UMD_DIR: &str = "Umd";
const CD_DIR: &str = "Cd";
const FRONT_DIR: &str = "Front";
const MAGIC: &[u8; 4] = b"SLC3";
const HEAD: usize = 32;
const STALL: Duration = Duration::from_secs(20);
pub const SCREEN_FROM: usize = 50;

type Stamp = (u64, u64);

fn stamps() -> &'static Mutex<HashMap<PathBuf, Stamp>> {
    static STAMPS: OnceLock<Mutex<HashMap<PathBuf, Stamp>>> = OnceLock::new();
    STAMPS.get_or_init(Mutex::default)
}

/// How many labels were forgotten: a date read before a forgetting may be the replaced label's.
static FORGOTTEN: AtomicU64 = AtomicU64::new(0);

pub fn learn_stamps(root: &Path) {
    let since = FORGOTTEN.load(Ordering::SeqCst);
    keep_learned(since, scan_stamps(root));
}

fn scan_stamps(root: &Path) -> HashMap<PathBuf, Stamp> {
    let mut learned = HashMap::new();
    for platform in Platform::ALL {
        let Ok(entries) = std::fs::read_dir(root.join("Labels").join(platform.dir_name())) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                learned.insert(entry.path(), stamp_of(&meta));
            }
        }
    }
    learned
}

/// A label written during the scan may have been dated before it was replaced: nothing learned
/// is kept then, and every label reads its own date until the next scan.
fn keep_learned(since: u64, learned: HashMap<PathBuf, Stamp>) {
    let mut stamps = stamps().lock().unwrap_or_else(|e| e.into_inner());
    *stamps = match FORGOTTEN.load(Ordering::SeqCst) == since {
        true => learned,
        false => HashMap::new(),
    };
}

static REFRESHING: AtomicUsize = AtomicUsize::new(0);

pub fn relearn_stamps(root: &Path) -> Option<thread::JoinHandle<()>> {
    REFRESHING.fetch_add(1, Ordering::AcqRel);
    let root = root.to_path_buf();
    let spawned = thread::Builder::new()
        .name("slot-label-stamps".into())
        .spawn(move || {
            learn_stamps(&root);
            REFRESHING.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        REFRESHING.fetch_sub(1, Ordering::AcqRel);
    }
    spawned.ok()
}

fn learned(src: &Path) -> Option<Stamp> {
    if REFRESHING.load(Ordering::Acquire) > 0 {
        return None;
    }
    stamps()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(src)
        .copied()
}

struct Publication {
    generation: AtomicU64,
    lock: Mutex<()>,
}

// Group cache writes by label stem so alternate FAT spellings share a lock.
// A fixed number of locks keeps the cache independent of the number of labels.
fn publication_for(src: &Path) -> &'static Publication {
    static PUBLICATIONS: [Publication; 64] = [const {
        Publication {
            generation: AtomicU64::new(0),
            lock: Mutex::new(()),
        }
    }; 64];

    let mut hash = DefaultHasher::new();
    for byte in src.file_stem().unwrap_or_default().as_encoded_bytes() {
        hash.write_u8(byte.to_ascii_lowercase());
    }
    &PUBLICATIONS[hash.finish() as usize % PUBLICATIONS.len()]
}

fn invalidate(src: &Path, forget: impl FnOnce(&mut HashMap<PathBuf, Stamp>)) {
    let publication = publication_for(src);
    let _guard = publication.lock.lock().unwrap_or_else(|e| e.into_inner());
    remove_cached_label(src);
    slot_ui::forget_label_dims(src);
    let mut stamps = stamps().lock().unwrap_or_else(|e| e.into_inner());
    forget(&mut stamps);
    FORGOTTEN.fetch_add(1, Ordering::SeqCst);
    publication.generation.fetch_add(1, Ordering::Release);
}

/// A label written since boot is no longer dated by what was learned then: its next drawing
/// reads its date again and rebuilds the disk cache even if the date and size match.
pub fn forget_stamp(src: &Path) {
    invalidate(src, |stamps| {
        stamps.remove(src);
    });
}

/// A file sent over the web file manager: on the card `emerald.png` is `Emerald.png`, so a date
/// learned under any case of its card path is forgotten. Says whether it was a label.
pub fn forget_sent(root: &Path, segs: &[String]) -> bool {
    // Any other file (a game, a save) would only drop the learned dates for nothing.
    if !segs
        .first()
        .is_some_and(|top| top.eq_ignore_ascii_case("Labels"))
    {
        return false;
    }
    let sent = segs.iter().fold(root.to_path_buf(), |p, s| p.join(s));
    invalidate(&sent, |stamps| {
        let sent = sent.to_string_lossy();
        stamps.retain(|learned, _| !learned.to_string_lossy().eq_ignore_ascii_case(&sent));
    });
    true
}

/// The card label a path names, `Labels/<platform>/<stem>.png` (any case): its card root,
/// platform and stem.
fn card_label(src: &Path) -> Option<(&Path, Platform, &std::ffi::OsStr)> {
    if !src
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return None;
    }
    let platform_dir = src.parent()?;
    let labels_dir = platform_dir.parent()?;
    let root = labels_dir.parent()?;
    if !labels_dir
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("Labels"))
    {
        return None;
    }
    let platform = Platform::ALL.into_iter().find(|platform| {
        platform_dir
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(platform.dir_name()))
    })?;
    Some((root, platform, src.file_stem()?))
}

/// Whether a path is a label of the card's label tree, the only pictures dated by this cache.
pub fn is_card_label(src: &Path) -> bool {
    card_label(src).is_some()
}

/// Updates may preserve both the filesystem timestamp and file length. Invalidate the
/// rendered entries as well as the learned date for a PNG in the card's label tree.
fn remove_cached_label(src: &Path) {
    let Some((root, platform, stem)) = card_label(src) else {
        return;
    };
    let dir = root.join(DIR).join(platform.dir_name());
    let mut failed = None;
    for name in [".lz4", ".fit.lz4", ".whole.lz4", ".rgba", ".fit.rgba"] {
        let mut file = stem.to_os_string();
        file.push(name);
        failed = failed.or(remove_cache_file(&dir.join(&file)));
        if matches!(platform, Platform::Ps1 | Platform::Dc) {
            failed = failed.or(remove_cache_file(&dir.join(LANCZOS_DIR).join(&file)));
        }
        if platform == Platform::Psp {
            failed = failed.or(remove_cache_file(&dir.join(UMD_DIR).join(&file)));
        }
        if slot_ui::in_case(platform) {
            failed = failed.or(remove_cache_file(&dir.join(CD_DIR).join(&file)));
        }
    }
    // A cache file that cannot go (a card mounted read-only) would be served again: say so,
    // once per label.
    if let Some((path, e)) = failed {
        eprintln!("slot: label cache: {}: {e}", path.display());
    }
}

/// A cache file removed, or already gone; any other failure is handed back.
fn remove_cache_file(path: &Path) -> Option<(PathBuf, std::io::Error)> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Some((path.to_path_buf(), e)),
        _ => None,
    }
}

fn remember(src: &Path, since: u64, stamp: Stamp) {
    let mut stamps = stamps().lock().unwrap_or_else(|e| e.into_inner());
    if FORGOTTEN.load(Ordering::SeqCst) == since {
        stamps.insert(src.to_path_buf(), stamp);
    }
}

pub fn label_art(root: &Path, cart: &Cart) -> Option<Vec<u8>> {
    label_art_with(root, cart, slot_ui::label_art_from)
}

fn label_art_with(
    root: &Path,
    cart: &Cart,
    render: impl FnOnce(&Cart, &Path, u32, u32) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    // A card photo is the card's whole face, never a label.
    let src = cart.label.as_deref().filter(|p| !slot_store::is_card_photo(p))?;
    let cached = cache_path(root, cart);
    cached_art(root, cart, src, &cached, label_size(cart), whole_face(cart), render)
}

/// The front of a disc console's case: the front of its box (`Boxes/`), and not its label, which is
/// its disc's.
pub fn front_art(root: &Path, cart: &Cart) -> Option<Vec<u8>> {
    let src = slot_store::box_front(root, cart.platform, &cart.stem)?;
    let render = |_: &Cart, src: &Path, _, _| {
        let bytes = crate::art::make::read_art(src).ok()?;
        slot_ui::front_art(&crate::art::make::as_png(&bytes)?)
    };
    let side = slot_ui::FRONT;
    cached_art(root, cart, &src, &front_path(root, cart), (side, side), None, render)
}

pub fn front_path(root: &Path, cart: &Cart) -> PathBuf {
    let dir = root.join(DIR).join(cart.platform.dir_name()).join(FRONT_DIR);
    dir.join(format!("{}.{EXT}", cart.stem))
}

/// A game's picture as its CD is printed with it, cached beside its label.
pub fn cd_print(root: &Path, cart: &Cart) -> Option<Vec<u8>> {
    let cached = cd_path(root, cart);
    let print = |_: &Cart, src: &Path, _, _| slot_ui::cd_print(src);
    let src = cart.label.as_deref().filter(|p| !slot_store::is_card_photo(p))?;
    cached_art(root, cart, src, &cached, (slot_ui::CD, slot_ui::CD), None, print)
}

pub fn cd_path(root: &Path, cart: &Cart) -> PathBuf {
    let dir = root.join(DIR).join(cart.platform.dir_name()).join(CD_DIR);
    dir.join(format!("{}.{EXT}", cart.stem))
}

fn cached_art(
    root: &Path,
    cart: &Cart,
    src: &Path,
    cached: &Path,
    (w, h): (u32, u32),
    face: Option<(u32, u32)>,
    render: impl FnOnce(&Cart, &Path, u32, u32) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let publication = publication_for(src);
    let generation = publication.generation.load(Ordering::Acquire);
    let known = learned(src);
    let stamp = match known {
        Some(s) => s,
        None => stamp(src)?,
    };
    let bytes = slot_ui::plain_file::read(cached, cache_bound(w, h, face)).unwrap_or_default();
    if let Some(art) = parse(&bytes, stamp, w, h, face) {
        return art;
    }
    let stamp = match known {
        Some(old) => {
            let since = FORGOTTEN.load(Ordering::SeqCst);
            let now = self::stamp(src)?;
            remember(src, since, now);
            if now != old {
                if let Some(art) = parse(&bytes, now, w, h, face) {
                    return art;
                }
            }
            now
        }
        None => stamp,
    };
    let art = match old_art(&cached.with_extension(OLD_EXT), stamp, w, h) {
        Some(art) => art,
        // One that panics is kept as no picture, like one that does not read: the same file would
        // panic at each visit.
        None => crate::cart_build::caught(|| render(cart, src, w, h)).flatten(),
    };
    if let Some(dir) = cached.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let (cw, ch) = match art.as_deref() {
        None => (0, 0),
        Some(rgba) => face
            .filter(|(fw, fh)| rgba.len() == (fw * fh * 4) as usize)
            .unwrap_or((w, h)),
    };
    let body = art.as_deref().map(|rgba| {
        if (cw, ch) != (w, h) {
            return lz4_flex::block::compress(rgba);
        }
        let rgb: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        lz4_flex::block::compress(&rgb)
    });
    let body = body.unwrap_or_default();
    let mut out = Vec::with_capacity(HEAD + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&stamp.0.to_le_bytes());
    out.extend_from_slice(&stamp.1.to_le_bytes());
    out.extend_from_slice(&cw.to_le_bytes());
    out.extend_from_slice(&ch.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    let _guard = publication.lock.lock().unwrap_or_else(|e| e.into_inner());
    if publication.generation.load(Ordering::Relaxed) != generation {
        return art;
    }
    if let Err(e) = slot_store::atomic_write(cached, &out) {
        eprintln!("slot: label cache: {}: {e}", cached.display());
    }
    let _ = std::fs::remove_file(cached.with_extension(OLD_EXT));
    if let Some(old) = cached_before(root, cart) {
        let _ = std::fs::remove_file(old.with_extension(OLD_EXT));
        let _ = std::fs::remove_file(old);
    }
    art
}

/// The picture the shelf shows a game with, and where it is cached.
fn shown(root: &Path, cart: &Cart) -> Option<(PathBuf, PathBuf, (u32, u32))> {
    if slot_ui::disc_case(cart.platform) {
        let src = slot_store::box_front(root, cart.platform, &cart.stem)?;
        return Some((src, front_path(root, cart), (slot_ui::FRONT, slot_ui::FRONT)));
    }
    Some((cart.label.clone()?, cache_path(root, cart), label_size(cart)))
}

/// When the picture the shelf shows a game with was made, and its weight.
pub fn shown_stamp(root: &Path, cart: &Cart) -> Option<(u64, u64)> {
    stamp(&shown(root, cart)?.0)
}

pub fn fresh(root: &Path, cart: &Cart) -> bool {
    let Some((src, cached, (w, h))) = shown(root, cart) else {
        return true;
    };
    let Some(stamp) = stamp(&src) else {
        return true;
    };
    slot_ui::plain_file::open(&cached)
        .and_then(|mut f| {
            let mut head = [0u8; HEAD];
            f.read_exact(&mut head)?;
            Ok((head, f.metadata()?.len()))
        })
        .is_ok_and(|(head, len)| {
            body_len(&head, stamp, w, h, whole_face(cart))
                .is_some_and(|(_, body)| len == (HEAD + body) as u64)
        })
}

pub fn stale<'a>(root: &Path, carts: impl Iterator<Item = &'a Cart>) -> Vec<Cart> {
    let mut listed = HashMap::new();
    let mut has = |dir: PathBuf, name: String| {
        let names = listed.entry(dir).or_insert_with_key(|dir| slot_store::listing(dir));
        names.contains_key(&name.to_lowercase())
    };
    carts
        .filter(|c| {
            let cached = match slot_ui::disc_case(c.platform) {
                true => {
                    let boxes = root.join(slot_store::BOXES_DIR).join(c.platform.dir_name());
                    let front = |ending: &&str| has(boxes.clone(), format!("{}{ending}", c.stem));
                    if !slot_store::BOX_ENDINGS.iter().filter(|e| e.starts_with(".front")).any(front) {
                        return false;
                    }
                    front_path(root, c)
                }
                false if c.label.is_none() => return false,
                false => cache_path(root, c),
            };
            let name = cached.file_name().map_or_else(String::new, |n| n.to_string_lossy().into());
            !has(cached.parent().map(Path::to_path_buf).unwrap_or_default(), name)
        })
        .cloned()
        .collect()
}

pub fn cache_path(root: &Path, cart: &Cart) -> PathBuf {
    // A fitted console label is cached apart from one filled before labels were fitted.
    let fit = if slot_ui::label_art_fits(cart) {
        ".fit"
    } else if slot_store::form_of(cart.shell).is_some() {
        // Whole on the form the player chose, where the same well may cut it otherwise.
        ".whole"
    } else {
        ""
    };
    // A PlayStation disc print shrunk with Lanczos3 is cached in a folder of its own, apart from
    // one block-averaged before; a PSP game's picture too, apart from the cut-out discs cached
    // as labels before (see `whole_face`): no stem holds a `/`, so no old cache name can land
    // in it, and each is cached again once.
    let dir = root.join(DIR).join(cart.platform.dir_name());
    let dir = match cart.platform {
        Platform::Ps1 | Platform::Dc => dir.join(LANCZOS_DIR),
        Platform::Psp => dir.join(UMD_DIR),
        _ => dir,
    };
    dir.join(format!("{}{fit}.{EXT}", cart.stem))
}

/// Where a PlayStation disc print was cached block-averaged, before Lanczos3, and a PSP game's
/// picture before a cut-out disc was cached as the UMD's whole face.
fn cached_before(root: &Path, cart: &Cart) -> Option<PathBuf> {
    matches!(cart.platform, Platform::Ps1 | Platform::Dc | Platform::Psp).then(|| {
        root.join(DIR)
            .join(cart.platform.dir_name())
            .join(format!("{}.{EXT}", cart.stem))
    })
}

pub struct Rebuild {
    done: Arc<AtomicUsize>,
    total: usize,
    seen: usize,
    moved: Instant,
    stall: Duration,
}

impl Rebuild {
    pub fn start(root: &Path, carts: Vec<Cart>) -> Self {
        Self::start_with_stall(root, carts, STALL)
    }

    pub fn start_with_stall(root: &Path, carts: Vec<Cart>, stall: Duration) -> Self {
        let total = carts.len();
        let done = Arc::new(AtomicUsize::new(0));
        let next = Arc::new(AtomicUsize::new(0));
        let carts = Arc::new(carts);
        let threads = thread::available_parallelism().map_or(1, |n| n.get());
        for n in 0..threads.min(total) {
            let (root, carts, next, done) = (
                root.to_path_buf(),
                carts.clone(),
                next.clone(),
                done.clone(),
            );
            let spawned = thread::Builder::new()
                .name(format!("slot-labels-{n}"))
                .spawn(move || loop {
                    let Some(cart) = carts.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        #[cfg(test)]
                        stall_tests::hold(&root);
                        slot_ui::shell_for(cart);
                        if slot_ui::disc_case(cart.platform) {
                            return front_art(&root, cart);
                        }
                        if slot_ui::in_case(cart.platform) {
                            cd_print(&root, cart);
                        }
                        label_art(&root, cart)
                    }));
                    done.fetch_add(1, Ordering::Release);
                });
            if let Err(e) = spawned {
                eprintln!("slot: label cache: rebuild thread failed to start: {e}");
            }
        }
        Rebuild {
            done,
            total,
            seen: 0,
            moved: Instant::now(),
            stall,
        }
    }

    /// Labels that no thread is making.
    #[cfg(test)]
    pub(crate) fn stuck(total: usize) -> Self {
        Rebuild { done: Arc::default(), total, seen: 0, moved: Instant::now(), stall: STALL }
    }

    pub fn on_screen(&self) -> bool {
        self.total >= SCREEN_FROM
    }

    pub fn done(&self) -> usize {
        self.done.load(Ordering::Acquire).min(self.total)
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn finished(&self) -> bool {
        self.done() == self.total
    }

    pub fn stalled(&mut self) -> bool {
        let done = self.done();
        if done != self.seen {
            self.seen = done;
            self.moved = Instant::now();
        }
        self.moved.elapsed() >= self.stall
    }
}

fn stamp(src: &Path) -> Option<Stamp> {
    std::fs::metadata(src).ok().map(|m| stamp_of(&m))
}

fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    (meta.len(), mtime)
}

/// The most a cache file of a w x h label can weigh: its head and the RGB compressed at worst,
/// or the whole face's RGBA when it is larger.
fn cache_bound(w: u32, h: u32, face: Option<(u32, u32)>) -> u64 {
    let rgb = (w as usize).saturating_mul(h as usize).saturating_mul(3);
    let rgba = face.map_or(0, |(fw, fh)| {
        (fw as usize).saturating_mul(fh as usize).saturating_mul(4)
    });
    (HEAD + lz4_flex::block::get_maximum_output_size(rgb.max(rgba))) as u64
}

/// A PSP game's cut-out disc is drawn as the UMD's whole face, its see-through corners included
/// (`slot_ui::label_art_from`): it is cached at that size with its alpha, where a label is
/// cached as RGB at the label's size. Cached as a label, it never read back and every UMD on
/// the shelf decoded its picture again each time it was drawn.
fn whole_face(cart: &Cart) -> Option<(u32, u32)> {
    (cart.platform == Platform::Psp).then_some((slot_ui::UMD_W, slot_ui::UMD_H))
}

fn old_art(path: &Path, stamp: Stamp, w: u32, h: u32) -> Option<Option<Vec<u8>>> {
    // An old cache file is a 24-byte head and the label's RGBA.
    let bytes = slot_ui::plain_file::read(path, 24 + u64::from(w) * u64::from(h) * 4).ok()?;
    let (head, rgba) = bytes.split_at_checked(24)?;
    let word = |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap_or_default());
    let half = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap_or_default());
    if (word(0), word(8)) != stamp {
        return None;
    }
    match (half(16), half(20)) {
        (0, 0) if rgba.is_empty() => Some(None),
        size if size == (w, h) && rgba.len() == (w * h * 4) as usize => Some(Some(rgba.to_vec())),
        _ => None,
    }
}

fn parse(
    bytes: &[u8],
    stamp: Stamp,
    w: u32,
    h: u32,
    face: Option<(u32, u32)>,
) -> Option<Option<Vec<u8>>> {
    let (head, body) = bytes.split_at_checked(HEAD)?;
    let ((cw, ch), len) = body_len(head, stamp, w, h, face)?;
    if body.len() != len {
        return None;
    }
    if (cw, ch) == (0, 0) {
        return Some(None);
    }
    if (cw, ch) != (w, h) {
        let rgba = lz4_flex::block::decompress(body, (cw * ch * 4) as usize).ok()?;
        return (rgba.len() == (cw * ch * 4) as usize).then_some(Some(rgba));
    }
    let rgb = lz4_flex::block::decompress(body, (w * h * 3) as usize).ok()?;
    if rgb.len() != (w * h * 3) as usize {
        return None;
    }
    Some(Some(
        rgb.chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
    ))
}

fn body_len(
    head: &[u8],
    stamp: Stamp,
    w: u32,
    h: u32,
    face: Option<(u32, u32)>,
) -> Option<((u32, u32), usize)> {
    let word = |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap_or_default());
    let half = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap_or_default());
    if &head[..4] != MAGIC || (word(4), word(12)) != stamp {
        return None;
    }
    let size = (half(20), half(24));
    let len = half(28) as usize;
    match size {
        (0, 0) if len == 0 => Some((size, 0)),
        size if size == (w, h) || Some(size) == face => Some((size, len)),
        _ => None,
    }
}

#[cfg(test)]
mod forgotten_tests {
    use super::*;

    // Each test its own label: two of them in one lock group could drop each other's cache.
    fn label(root: &Path, stem: &str, bytes: &[u8]) -> PathBuf {
        let path = root.join("Labels/NES").join(format!("{stem}.png"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn kept(src: &Path) -> Option<Stamp> {
        stamps()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(src)
            .copied()
    }

    #[test]
    fn a_label_replaced_while_the_dates_are_learned_is_not_kept_with_its_old_date() {
        let d = tempfile::tempdir().unwrap();
        let src = label(d.path(), "Metroid", b"old");
        let since = FORGOTTEN.load(Ordering::SeqCst);
        let learned = scan_stamps(d.path());
        let old = stamp(&src).unwrap();
        assert_eq!(learned.get(&src), Some(&old));
        label(d.path(), "Metroid", b"the new label");
        forget_stamp(&src);
        keep_learned(since, learned);
        assert_ne!(
            kept(&src),
            Some(old),
            "the replaced label kept its old date"
        );
    }

    #[test]
    fn a_label_replaced_while_its_date_is_read_again_is_not_kept_with_its_old_date() {
        let d = tempfile::tempdir().unwrap();
        let src = label(d.path(), "Kirby", b"old");
        let since = FORGOTTEN.load(Ordering::SeqCst);
        let old = stamp(&src).unwrap();
        label(d.path(), "Kirby", b"the new label");
        forget_stamp(&src);
        remember(&src, since, old);
        assert_ne!(
            kept(&src),
            Some(old),
            "the replaced label kept its old date"
        );
    }

    #[test]
    fn a_render_started_before_a_replacement_cannot_overwrite_the_new_cache() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let src = label(root, "Zelda", &[0]);
        // A forgetting in the same lock group by a test running alongside would drop this cache.
        for other in ["Metroid", "Kirby", "Emerald"] {
            assert!(
                !std::ptr::eq(publication_for(&src), publication_for(Path::new(other))),
                "Zelda shares a lock group with {other}"
            );
        }
        let cart = Cart {
            platform: Platform::Nes,
            stem: "Zelda".into(),
            rom: root.join("Games/NES/Zelda.nes"),
            label: Some(src.clone()),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let modified = std::fs::metadata(&src).unwrap().modified().unwrap();
        let before = stamp(&src).unwrap();
        let (rendered, old_is_ready) = std::sync::mpsc::channel();
        let (resume, wait_for_replacement) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            let old_cart = &cart;
            let old = scope.spawn(move || {
                label_art_with(root, old_cart, |_, _, w, h| {
                    let red = [200, 10, 10, 255].repeat((w * h) as usize);
                    rendered.send(()).unwrap();
                    wait_for_replacement
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                    Some(red)
                })
            });
            old_is_ready.recv_timeout(Duration::from_secs(5)).unwrap();
            crate::art::make::write_replacing(&src, &[1]).unwrap();
            std::fs::File::options()
                .write(true)
                .open(&src)
                .unwrap()
                .set_modified(modified)
                .unwrap();
            assert_eq!(stamp(&src), Some(before));
            let new = label_art_with(root, &cart, |_, _, w, h| {
                Some([10, 10, 200, 255].repeat((w * h) as usize))
            })
            .unwrap();
            resume.send(()).unwrap();
            let _ = old.join().unwrap();
            let cached = label_art_with(root, &cart, |_, _, _, _| panic!("the new cache was lost"));
            assert!(
                cached.as_ref() == Some(&new),
                "the old render overwrote the new cache"
            );
        });
    }

    #[test]
    fn only_a_png_of_the_label_tree_is_a_card_label() {
        let root = Path::new("card");
        assert!(is_card_label(&root.join("Labels/NES/Zelda.png")));
        assert!(is_card_label(&root.join("labels/nes/Zelda.PNG")));
        for other in [
            "Labels/NES/Zelda.jpg",
            "Labels/Zelda.png",
            "Labels/Atari/Zelda.png",
        ] {
            assert!(
                !is_card_label(&root.join(other)),
                "{other} taken for a label"
            );
        }
        for other in [
            "Cache/art/crc.txt",
            "Cache/art/index.json",
            "Cache/art/studio/real.png",
        ] {
            assert!(
                !is_card_label(&root.join(other)),
                "{other} taken for a label"
            );
        }
    }

    #[test]
    fn a_game_sent_over_the_web_drops_no_learned_date() {
        let d = tempfile::tempdir().unwrap();
        let game = ["Games", "GBA", "Emerald.gba"].map(String::from);
        assert!(
            !forget_sent(d.path(), &game),
            "a game sent over the web dropped the learned dates"
        );
        let label = ["Labels", "GBA", "Emerald.png"].map(String::from);
        assert!(
            forget_sent(d.path(), &label),
            "a label sent over the web kept its date"
        );
    }
}

#[cfg(test)]
mod failed_drawing_tests {
    use super::*;
    use crate::cart_workers_tests::{cart, png_of};
    use std::panic::{catch_unwind, AssertUnwindSafe};

    #[test]
    fn a_label_whose_drawing_panics_is_set_aside_until_it_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let c = cart(d.path(), slot_store::Platform::Gba, 0, Some((8, 8)));
        let cached = d.path().join("Cache").join("G0.slab");
        let tries = AtomicUsize::new(0);
        let visit = || {
            let draw = |_: &Cart, _: &Path, _, _| {
                tries.fetch_add(1, Ordering::SeqCst);
                panic!("this label cannot be drawn")
            };
            let art = || cached_art(d.path(), &c, c.label.as_deref().unwrap(), &cached, (8, 8), None, draw);
            assert_eq!(catch_unwind(AssertUnwindSafe(art)).ok(), Some(None));
        };
        visit();
        visit();
        assert_eq!(tries.load(Ordering::SeqCst), 1, "drawn again at the second visit");
        let label = c.label.as_ref().unwrap();
        crate::art::make::write_replacing(label, &png_of((9, 9))).unwrap();
        forget_stamp(label);
        visit();
        assert_eq!(tries.load(Ordering::SeqCst), 2, "a new picture is drawn");
    }
}

#[cfg(test)]
mod stall_tests {
    use super::*;

    /// The card roots whose rebuild holds before each label, as a label read that never returns
    /// would. A FIFO no longer holds the read (see `slot_ui::plain_file`), and never did on
    /// Windows.
    static HELD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    fn held(root: &Path) -> bool {
        HELD.lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|r| r == root)
    }

    pub(super) fn hold(root: &Path) {
        while held(root) {
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// A root held until dropped, even when an assertion fails first.
    struct Held(PathBuf);

    impl Drop for Held {
        fn drop(&mut self) {
            HELD.lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|r| r != &self.0);
        }
    }

    #[test]
    fn a_rebuild_that_stops_moving_lets_the_shelf_come_up() {
        let d = tempfile::tempdir().unwrap();
        let cart = Cart {
            platform: Platform::Gba,
            stem: "Stuck".into(),
            rom: d.path().join("Games/GBA/Stuck.gba"),
            label: Some(d.path().join("Labels/GBA/Stuck.png")),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let root = d.path().to_path_buf();
        HELD.lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(root.clone());
        let _held = Held(root.clone());
        let mut rebuild = Rebuild::start_with_stall(&root, vec![cart], Duration::from_millis(300));
        let began = Instant::now();
        while !rebuild.stalled() {
            assert!(
                began.elapsed().as_secs() < 5,
                "a label read that never returned held the screen"
            );
            thread::sleep(Duration::from_millis(20));
        }
        assert!(!rebuild.finished());
    }
}

#[cfg(all(test, unix))]
mod fifo_tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;

    fn mkfifo(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path; mkfifo only creates the node.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    }

    /// A Game Boy Advance cart wearing a small PNG label.
    fn cart(root: &Path) -> Cart {
        let label = root.join("Labels/GBA/A.png");
        std::fs::create_dir_all(label.parent().unwrap()).unwrap();
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, 4, 4);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[90u8; 64])
                .unwrap();
        }
        std::fs::write(&label, png).unwrap();
        Cart {
            platform: Platform::Gba,
            stem: "A".into(),
            rom: root.join("Games/GBA/A.gba"),
            label: Some(label),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        }
    }

    /// Whether the label's art comes back within 5 s.
    fn answers(root: &Path, cart: Cart) -> bool {
        let root = root.to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(label_art(&root, &cart));
        });
        rx.recv_timeout(Duration::from_secs(5)).is_ok()
    }

    #[test]
    fn a_fifo_in_place_of_the_cache_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let cart = cart(dir.path());
        mkfifo(&cache_path(dir.path(), &cart));
        assert!(answers(dir.path(), cart));
    }

    #[test]
    fn a_fifo_in_place_of_the_old_cache_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let cart = cart(dir.path());
        mkfifo(&cache_path(dir.path(), &cart).with_extension(OLD_EXT));
        assert!(answers(dir.path(), cart));
    }

    #[test]
    fn a_fifo_in_place_of_the_cache_is_not_fresh_and_does_not_block() {
        let dir = tempfile::tempdir().unwrap();
        let cart = cart(dir.path());
        mkfifo(&cache_path(dir.path(), &cart));
        let root = dir.path().to_path_buf();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(fresh(&root, &cart));
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(false));
    }
}
