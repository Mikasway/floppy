use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use slot_store::{Cart, Platform};

use super::blocked;
use super::cart_photos;
use super::covers;
use super::floppy_set;
use super::front_fetch;
use super::fronts;
use super::index::{ArtIndex, Entry, Look};
use super::kept;
use super::make::{self, Kind};
use super::rom;
use super::source::{self, Source};
use crate::update::{self, UpdateFail};
use slot_ui::house_label::{glance, logo_tag, looks_same};

pub const ART_BASE: &str = "https://art.slot-cfw.fyi/";
const CACHE: &str = "Cache/art";
const FETCH_THREADS: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum ArtJob {
    FetchMissing(Kind),
    /// Fetches for every game, the pictures already there replaced.
    ReplaceAll(Kind),
    FetchBoxArt,
    Cancel,
    StudioFetch(Cart),
    StudioClose {
        cart: Cart,
        ground: Option<[u8; 3]>,
        look: Option<Look>,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudioArt {
    pub stem: String,
    pub real: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub wheel: Option<PathBuf>,
    pub duplicates: bool,
    /// What a disc console's box can wear.
    pub fronts: Vec<super::front_choices::Front>,
    pub logo_worn: Option<[u8; 3]>,
    pub look: Option<Look>,
    pub failed: Option<UpdateFail>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArtEvent {
    Counted(usize),
    Landed {
        stem: String,
        platform: Platform,
        path: PathBuf,
    },
    Missed {
        stem: String,
    },
    BoxLanded {
        stem: String,
        platform: Platform,
    },
    /// How many games got a cheat file on this run, sent just before `Done`.
    Cheats(usize),
    Done {
        landed: usize,
        missed: Vec<String>,
    },
    Failed(UpdateFail),
    StudioArt(StudioArt),
    StudioSaved(String),
}

pub enum IndexFetch {
    Fresh { body: Vec<u8>, etag: Option<String> },
    NotModified,
}

pub fn load_index(
    root: &Path,
    get: &mut dyn FnMut(Option<&str>) -> Result<IndexFetch, UpdateFail>,
) -> Result<ArtIndex, UpdateFail> {
    let dir = root.join(CACHE);
    let (json, tag) = (dir.join("index.json"), dir.join("index.etag"));
    let cached = std::fs::read_to_string(&json)
        .ok()
        .and_then(|text| ArtIndex::parse(&text));
    let etag = cached
        .as_ref()
        .and_then(|_| std::fs::read_to_string(&tag).ok());
    let from_cache = |fail: UpdateFail| cached.ok_or(fail);
    match get(etag.as_deref()) {
        Ok(IndexFetch::Fresh { body, etag }) => {
            let Some(index) = std::str::from_utf8(&body).ok().and_then(ArtIndex::parse) else {
                return from_cache(UpdateFail::Bad);
            };
            let _ = std::fs::remove_file(&tag);
            let saved = make::write_replacing(&json, &body).is_ok();
            if let (true, Some(t)) = (saved, etag) {
                let _ = make::write_replacing(&tag, t.as_bytes());
            }
            Ok(index)
        }
        Ok(IndexFetch::NotModified) => from_cache(UpdateFail::Bad),
        Err(e) => from_cache(e),
    }
}

fn other(kind: Kind) -> Kind {
    match kind {
        Kind::Real => Kind::Logo,
        Kind::Logo => Kind::Real,
    }
}

fn path_of(entry: &Entry, kind: Kind) -> Option<&str> {
    match kind {
        Kind::Real => entry.real.as_deref(),
        Kind::Logo => entry.logo.as_deref(),
    }
}

fn make_one(kind: Kind, bytes: &[u8], look: Option<&Look>, cart: &Cart) -> Option<Vec<u8>> {
    match kind {
        Kind::Real => make::real_label(bytes, cart.platform),
        Kind::Logo => make::logo_label(bytes, look, &cart.stem, cart.platform),
    }
}

pub(super) fn lost(e: &UpdateFail) -> bool {
    matches!(
        e,
        UpdateFail::Offline | UpdateFail::Clock | UpdateFail::NoWifi
    )
}

fn got(
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
    url: &str,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    match fetch(url) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if lost(&e) => Err(e),
        Err(_) => Ok(None),
    }
}

fn image(
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
    path: &str,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    if let Some(stem) = path.strip_suffix(".png") {
        if let Some(bytes) = got(fetch, &format!("{ART_BASE}{stem}.webp"))? {
            return Ok(Some(bytes));
        }
    }
    got(fetch, &format!("{ART_BASE}{path}"))
}

fn label_for(
    root: &Path,
    cart: &Cart,
    kind: Kind,
    index: &ArtIndex,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    if blocked::is_blocked(cart.platform, &cart.stem) {
        return Ok(None);
    }
    if kind == Kind::Real {
        if let Some(png) = floppy_set::label(root, cart, fetch)? {
            return Ok(Some(png));
        }
    }
    slot_label(root, cart, kind, index, fetch)
}

/// The label of the Slot art set.
pub(super) fn slot_label(
    root: &Path,
    cart: &Cart,
    kind: Kind,
    index: &ArtIndex,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    // The index lists handheld games only, and a disc would be read whole to look there.
    if cart.platform.is_console() {
        return Ok(None);
    }
    let Ok(crc) = rom::cached_crc(root, &cart.rom) else {
        return Ok(None);
    };
    let Some(entry) = index.get(crc) else {
        return Ok(None);
    };
    for k in [kind, other(kind)] {
        let Some(path) = path_of(entry, k) else {
            continue;
        };
        let Some(bytes) = image(fetch, path)? else {
            continue;
        };
        if let Some(png) = make_one(k, &bytes, entry.look.as_ref(), cart) {
            source::note(root, &png, Source::Slot, None);
            return Ok(Some(png));
        }
    }
    Ok(None)
}

enum Outcome {
    Landed(Cart, PathBuf),
    Kept,
    Missed(String),
    Lost(UpdateFail),
}

fn one_cart(
    root: &Path,
    cart: Cart,
    kind: Kind,
    replace: bool,
    index: &ArtIndex,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, UpdateFail> + Sync),
) -> Outcome {
    let path = make::label_path(root, &cart);
    let spent = std::cell::Cell::new(std::time::Duration::ZERO);
    let mut timed = |url: &str| {
        let at = std::time::Instant::now();
        let out = fetch(url);
        spent.set(spent.get() + at.elapsed());
        out
    };
    let began = std::time::Instant::now();
    let made = match label_for(root, &cart, kind, index, &mut timed) {
        Ok(made) => made,
        Err(e) => return Outcome::Lost(e),
    };
    let made_in = began.elapsed();
    let written = made.map(|png| kept::write(root, &cart, &png, replace));
    eprintln!(
        "slot: art: {} download {} ms, hash and make {} ms, write {} ms",
        cart.stem,
        spent.get().as_millis(),
        made_in.saturating_sub(spent.get()).as_millis(),
        began.elapsed().saturating_sub(made_in).as_millis(),
    );
    match written {
        Some(Ok(true)) => {
            let mut labeled = cart.clone();
            labeled.label = Some(path.clone());
            let _ = crate::label_cache::label_art(root, &labeled);
            Outcome::Landed(cart, path)
        }
        Some(Ok(false)) => Outcome::Kept,
        Some(Err(_)) | None => Outcome::Missed(cart.stem),
    }
}

pub fn fetch_one(root: &Path, cart: Cart, index: &ArtIndex, agent: &ureq::Agent) -> bool {
    fronts::complete(root, &cart, &|url| fetch_art(agent, url), &|url| front_fetch::get(agent, url));
    let outcome = one_cart(root, cart, Kind::Real, false, index, &|url| {
        fetch_art(agent, url)
    });
    matches!(outcome, Outcome::Landed(..))
}

pub fn load_art_index(root: &Path) -> Result<ArtIndex, UpdateFail> {
    load_index(root, &mut get_index)
}

pub fn fetch_missing_with(
    root: &Path,
    kind: Kind,
    index: &ArtIndex,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, UpdateFail> + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
    emit: &mut dyn FnMut(ArtEvent),
) {
    fetch_with(root, kind, false, index, fetch, cancelled, emit)
}

/// `fetch_missing_with`, or with `replace` every handheld cart, its picture written over.
pub fn fetch_with(
    root: &Path,
    kind: Kind,
    replace: bool,
    index: &ArtIndex,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, UpdateFail> + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
    emit: &mut dyn FnMut(ArtEvent),
) {
    let carts = rom::art_targets(root, replace);
    emit(ArtEvent::Counted(carts.len()));
    let next = AtomicUsize::new(0);
    let lost = AtomicBool::new(false);
    let (tx, rx) = channel::<Outcome>();
    let (mut landed, mut missed) = (0, Vec::new());
    let mut failed = None;
    std::thread::scope(|scope| {
        for _ in 0..FETCH_THREADS {
            let (tx, carts, next, lost) = (tx.clone(), &carts, &next, &lost);
            scope.spawn(move || loop {
                if cancelled() || lost.load(Ordering::SeqCst) {
                    return;
                }
                let Some(cart) = carts.get(next.fetch_add(1, Ordering::SeqCst)).cloned() else {
                    return;
                };
                let outcome = one_cart(root, cart, kind, replace, index, fetch);
                if matches!(outcome, Outcome::Lost(_)) {
                    lost.store(true, Ordering::SeqCst);
                }
                if tx.send(outcome).is_err() {
                    return;
                }
            });
        }
        drop(tx);
        for outcome in rx {
            match outcome {
                Outcome::Landed(cart, path) => {
                    landed += 1;
                    emit(ArtEvent::Landed {
                        stem: cart.stem,
                        platform: cart.platform,
                        path,
                    });
                }
                Outcome::Kept => {}
                Outcome::Missed(stem) => {
                    missed.push(stem.clone());
                    emit(ArtEvent::Missed { stem });
                }
                Outcome::Lost(e) => failed = Some(e),
            }
        }
    });
    match failed {
        Some(e) => emit(ArtEvent::Failed(e)),
        None => emit(ArtEvent::Done { landed, missed }),
    }
}

const BOX_CACHE: &str = "Cache/art/box";
const WHEEL_CACHE: &str = "Cache/art/wheel";

pub fn box_art_paths(root: &Path, cart: &Cart) -> (PathBuf, PathBuf) {
    let name = format!("{}.png", cart.stem);
    let dir = cart.platform.dir_name();
    (
        root.join(BOX_CACHE).join(dir).join(&name),
        root.join(WHEEL_CACHE).join(dir).join(&name),
    )
}

enum BoxOutcome {
    Landed(Cart),
    Missed(String),
    Lost(UpdateFail),
}

fn wants_box_art(root: &Path, cart: &Cart, index: &ArtIndex) -> bool {
    let (boxed, logo) = box_art_paths(root, cart);
    if !boxed.is_file() {
        return true;
    }
    if logo.is_file() {
        return false;
    }
    rom::cached_crc(root, &cart.rom)
        .ok()
        .and_then(|crc| index.get(crc))
        .is_some_and(|e| e.logo.is_some())
}

fn one_box(
    root: &Path,
    cart: Cart,
    index: &ArtIndex,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, UpdateFail> + Sync),
) -> BoxOutcome {
    let Some(entry) = rom::cached_crc(root, &cart.rom)
        .ok()
        .and_then(|crc| index.get(crc))
    else {
        return BoxOutcome::Missed(cart.stem);
    };
    let (boxed, logo) = box_art_paths(root, &cart);
    let mut got_any = false;
    for (want, path) in [(&entry.boxed, boxed), (&entry.logo, logo)] {
        let Some(want) = want.as_deref().filter(|_| !path.is_file()) else {
            continue;
        };
        let bytes = match image(&mut |url| fetch(url), want) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => continue,
            Err(e) => return BoxOutcome::Lost(e),
        };
        let Some(png) = make::as_png(&bytes) else {
            continue;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        got_any |= make::write_replacing(&path, &png).is_ok();
    }
    match got_any {
        true => BoxOutcome::Landed(cart),
        false => BoxOutcome::Missed(cart.stem),
    }
}

pub fn fetch_box_art_with(
    root: &Path,
    index: &ArtIndex,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, UpdateFail> + Sync),
    cancelled: &(dyn Fn() -> bool + Sync),
    emit: &mut dyn FnMut(ArtEvent),
) {
    let carts: Vec<Cart> = slot_store::scan(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| !c.platform.is_console() && wants_box_art(root, c, index))
        .collect();
    emit(ArtEvent::Counted(carts.len()));
    let next = AtomicUsize::new(0);
    let lost = AtomicBool::new(false);
    let (tx, rx) = channel::<BoxOutcome>();
    let (mut landed, mut missed) = (0, Vec::new());
    let mut failed = None;
    std::thread::scope(|scope| {
        for _ in 0..FETCH_THREADS {
            let (tx, carts, next, lost) = (tx.clone(), &carts, &next, &lost);
            scope.spawn(move || loop {
                if cancelled() || lost.load(Ordering::SeqCst) {
                    return;
                }
                let Some(cart) = carts.get(next.fetch_add(1, Ordering::SeqCst)).cloned() else {
                    return;
                };
                let outcome = one_box(root, cart, index, fetch);
                if matches!(outcome, BoxOutcome::Lost(_)) {
                    lost.store(true, Ordering::SeqCst);
                }
                if tx.send(outcome).is_err() {
                    return;
                }
            });
        }
        drop(tx);
        for outcome in rx {
            match outcome {
                BoxOutcome::Landed(cart) => {
                    landed += 1;
                    emit(ArtEvent::BoxLanded {
                        stem: cart.stem,
                        platform: cart.platform,
                    });
                }
                BoxOutcome::Missed(stem) => {
                    missed.push(stem.clone());
                    emit(ArtEvent::Missed { stem });
                }
                BoxOutcome::Lost(e) => failed = Some(e),
            }
        }
    });
    match failed {
        Some(e) => emit(ArtEvent::Failed(e)),
        None => emit(ArtEvent::Done { landed, missed }),
    }
}

pub fn studio_art_with(
    root: &Path,
    cart: &Cart,
    index: &ArtIndex,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
) -> StudioArt {
    let mut art = StudioArt {
        stem: cart.stem.clone(),
        ..StudioArt::default()
    };
    let Ok(crc) = rom::cached_crc(root, &cart.rom) else {
        return art;
    };
    let entry = index.get(crc);
    art.look = entry.and_then(|e| e.look.clone());
    let dir = root.join(make::STUDIO_CACHE);
    let label = make::label_path(root, cart);
    let worn = make::read_art(&label).ok();
    let worn_glance = worn.as_deref().and_then(glance);
    let worn_tagged = worn.as_deref().is_some_and(|png| logo_tag(png).is_some());
    let mut seen: Vec<Vec<u8>> = worn_glance.iter().cloned().collect();
    for kind in [Kind::Real, Kind::Logo] {
        let mut bytes = None;
        if let Some(path) = entry.and_then(|e| path_of(e, kind)) {
            match image(fetch, path) {
                Ok(b) => bytes = b,
                Err(e) => {
                    art.failed = Some(e);
                    return art;
                }
            }
        }
        let Some(bytes) = bytes else {
            continue;
        };
        let Some(png) = make_one(kind, &bytes, entry.and_then(|e| e.look.as_ref()), cart) else {
            continue;
        };
        source::note(root, &png, Source::Slot, None);
        let name = match kind {
            Kind::Real => "real.png",
            Kind::Logo => "logo.png",
        };
        if kind == Kind::Logo {
            let wheel = dir.join("wheel.png");
            let written = make::as_png(&bytes).map(|png| make::write_replacing(&wheel, &png));
            if matches!(written, Some(Ok(()))) {
                art.wheel = Some(wheel);
            }
        }
        let Some(look) = glance(&png) else {
            continue;
        };
        let worn_it = worn_glance.as_ref().is_some_and(|w| looks_same(w, &look));
        if kind == Kind::Logo && worn_it && !worn_tagged {
            let _ = make::relabel(root, cart, &png);
            art.logo_worn = logo_tag(&png);
        }
        if seen.iter().any(|s| looks_same(s, &look)) {
            art.duplicates = true;
            continue;
        }
        seen.push(look);
        let out = dir.join(name);
        if make::write_replacing(&out, &png).is_err() {
            continue;
        }
        match kind {
            Kind::Real => art.real = Some(out),
            Kind::Logo => art.logo = Some(out),
        }
    }
    art
}

pub trait ArtJobs: Send {
    fn ask(&mut self, job: ArtJob);

    fn take(&mut self) -> Option<ArtEvent>;
}

struct NoArt;

impl ArtJobs for NoArt {
    fn ask(&mut self, _job: ArtJob) {}

    fn take(&mut self) -> Option<ArtEvent> {
        None
    }
}

pub fn no_art_jobs() -> Box<dyn ArtJobs> {
    Box::new(NoArt)
}

#[derive(Default)]
pub struct Runs {
    current: Option<Arc<AtomicBool>>,
}

impl Runs {
    pub fn start(&mut self) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.current = Some(flag.clone());
        flag
    }

    pub fn cancel(&mut self) {
        if let Some(flag) = &self.current {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

enum Work {
    Fetch(Kind, bool, Arc<AtomicBool>),
    Boxes(Arc<AtomicBool>),
    Studio(Cart),
    Close(Cart, Option<[u8; 3]>, Option<Look>),
}

struct ArtQueue {
    jobs: Sender<Work>,
    events: Receiver<ArtEvent>,
    runs: Runs,
}

impl ArtJobs for ArtQueue {
    fn ask(&mut self, job: ArtJob) {
        match job {
            ArtJob::FetchMissing(kind) => {
                let _ = self.jobs.send(Work::Fetch(kind, false, self.runs.start()));
            }
            ArtJob::ReplaceAll(kind) => {
                let _ = self.jobs.send(Work::Fetch(kind, true, self.runs.start()));
            }
            ArtJob::FetchBoxArt => {
                let _ = self.jobs.send(Work::Boxes(self.runs.start()));
            }
            ArtJob::StudioFetch(cart) => {
                let _ = self.jobs.send(Work::Studio(cart));
            }
            ArtJob::StudioClose { cart, ground, look } => {
                let _ = self.jobs.send(Work::Close(cart, ground, look));
            }
            ArtJob::Cancel => self.runs.cancel(),
        }
    }

    fn take(&mut self) -> Option<ArtEvent> {
        self.events.try_recv().ok()
    }
}

pub fn art_jobs(root: PathBuf) -> Box<dyn ArtJobs> {
    let (jobs, rx) = channel::<Work>();
    let (tx, events) = channel::<ArtEvent>();
    std::thread::spawn(move || {
        for work in rx {
            match work {
                Work::Fetch(kind, replace, flag) => {
                    if flag.load(Ordering::SeqCst) {
                        let _ = tx.send(ArtEvent::Done {
                            landed: 0,
                            missed: Vec::new(),
                        });
                    } else {
                        run(&root, kind, replace, &flag, &tx);
                    }
                }
                Work::Boxes(flag) => run_boxes(&root, &flag, &tx),
                Work::Studio(cart) => {
                    let _ = tx.send(ArtEvent::StudioArt(studio_run(&root, &cart)));
                }
                Work::Close(cart, ground, look) => {
                    studio_save(&root, &cart, ground, look.as_ref());
                    let _ = tx.send(ArtEvent::StudioSaved(cart.stem));
                }
            }
        }
    });
    Box::new(ArtQueue {
        jobs,
        events,
        runs: Runs::default(),
    })
}

pub fn studio_save(root: &Path, cart: &Cart, ground: Option<[u8; 3]>, look: Option<&Look>) {
    let dir = root.join(make::STUDIO_CACHE);
    if let Ok(wheel) = make::read_art(&dir.join("wheel.png")) {
        let look = match ground {
            Some(ground) => Some(Look {
                ground,
                band: look.and_then(|l| l.band),
            }),
            None => look.cloned(),
        };
        if let Some(png) = make::logo_label(&wheel, look.as_ref(), &cart.stem, cart.platform) {
            source::note(root, &png, Source::Slot, None);
            let _ = make::relabel(root, cart, &png);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

fn studio_run(root: &Path, cart: &Cart) -> StudioArt {
    let failed = |e| StudioArt {
        stem: cart.stem.clone(),
        failed: Some(e),
        ..StudioArt::default()
    };
    if update::clock_is_wrong(update::now_unix()) {
        return failed(UpdateFail::Clock);
    }
    let _ = std::fs::remove_dir_all(root.join(make::STUDIO_CACHE));
    if let Err(e) = update::wait_online() {
        return failed(e);
    }
    let agent = update::agent(update::DOWNLOAD_TIMEOUT);
    if cart.platform.is_console() {
        let fetch = |url: &str| fetch_art(&agent, url);
        let mut art = console_studio_art_with(root, cart, &fetch);
        if slot_ui::disc_case(cart.platform) {
            let pin = |url: &str| front_fetch::get(&agent, url);
            art.fronts = super::front_choices::with_servers(root, cart, &fetch, &pin);
        }
        return art;
    }
    let index = match load_index(root, &mut get_index) {
        Ok(index) => index,
        Err(e) => return failed(e),
    };
    studio_art_with(root, cart, &index, &mut |url| fetch_art(&agent, url))
}

/// The labels the studio offers a console game: the real one cut from a photo of the cart,
/// disc or UMD (Real), and its box or title screen (Logo). The slot art set holds Game Boy
/// labels only, so these come from the photo lists and the libretro thumbnails.
pub fn console_studio_art_with(
    root: &Path,
    cart: &Cart,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> StudioArt {
    let mut art = StudioArt {
        stem: cart.stem.clone(),
        ..StudioArt::default()
    };
    if blocked::is_blocked(cart.platform, &cart.stem) {
        return art;
    }
    let dir = root.join(make::STUDIO_CACHE);
    if std::fs::create_dir_all(&dir).is_err() {
        art.failed = Some(UpdateFail::Space);
        return art;
    }
    let worn = make::read_art(&make::label_path(root, cart)).ok();
    let mut seen: Vec<Vec<u8>> = worn.as_deref().and_then(glance).into_iter().collect();
    let mut photo = None;
    for spec in cart_photos::specs(cart) {
        let index = cart_photos::PhotoIndex::load(root, spec);
        match cart_photos::cut_label(root, cart, spec, &index, fetch) {
            Ok(Some(png)) => {
                photo = Some(png);
                break;
            }
            Ok(None) => {}
            Err(e) => {
                art.failed = Some(e);
                return art;
            }
        }
    }
    let cover = match covers::names(root, cart.platform, fetch) {
        Ok(names) => match covers::cover(root, cart, &names, fetch) {
            Ok(cover) => cover,
            Err(e) => {
                art.failed = Some(e);
                return art;
            }
        },
        Err(UpdateFail::Download | UpdateFail::Bad) => None,
        Err(e) => {
            art.failed = Some(e);
            return art;
        }
    };
    for (png, name) in [(photo, "real.png"), (cover, "logo.png")] {
        let Some(png) = png else {
            continue;
        };
        let Some(look) = glance(&png) else {
            continue;
        };
        if seen.iter().any(|s| looks_same(s, &look)) {
            art.duplicates = true;
            continue;
        }
        seen.push(look);
        let out = dir.join(name);
        if make::write_replacing(&out, &png).is_err() {
            continue;
        }
        match name {
            "real.png" => art.real = Some(out),
            _ => art.logo = Some(out),
        }
    }
    art
}

fn run(root: &Path, kind: Kind, replace: bool, cancel: &AtomicBool, tx: &Sender<ArtEvent>) {
    if update::clock_is_wrong(update::now_unix()) {
        let _ = tx.send(ArtEvent::Failed(UpdateFail::Clock));
        return;
    }
    if let Err(e) = update::wait_online() {
        let _ = tx.send(ArtEvent::Failed(e));
        return;
    }
    let agent = update::agent(update::DOWNLOAD_TIMEOUT);
    let consoles = covers::targets(root, replace);
    // The handheld run's own end is held back: the console covers follow it, and the run ends
    // once both are done, with both counted.
    let mut ended: Option<(usize, Vec<String>)> = None;
    match load_index(root, &mut get_index) {
        Ok(index) => fetch_with(
            root,
            kind,
            replace,
            &index,
            &|url| fetch_art(&agent, url),
            &|| cancel.load(Ordering::SeqCst),
            &mut |e| match e {
                ArtEvent::Counted(n) => {
                    let _ = tx.send(ArtEvent::Counted(n + consoles.len()));
                }
                ArtEvent::Done { landed, missed } => ended = Some((landed, missed)),
                e => {
                    let _ = tx.send(e);
                }
            },
        ),
        Err(e) if consoles.is_empty() => {
            let _ = tx.send(ArtEvent::Failed(e));
        }
        Err(_) => {
            let _ = tx.send(ArtEvent::Counted(consoles.len()));
            ended = Some((0, Vec::new()));
        }
    }
    let Some((mut landed, mut missed)) = ended else {
        return;
    };
    let fetch = |url: &str| fetch_art(&agent, url);
    let stopped = || cancel.load(Ordering::SeqCst);
    if !console_covers(
        root,
        &consoles,
        replace,
        &stopped,
        &fetch,
        &|url| front_fetch::get(&agent, url),
        tx,
        &mut landed,
        &mut missed,
    ) {
        return;
    }
    // The games' cheats come along with their pictures: a game is played with Wi-Fi off.
    match super::cheats::fetch_missing(root, &fetch, &stopped) {
        Ok(n) => {
            if n > 0 {
                eprintln!("slot: cheats: {n} games got theirs");
            }
            let _ = tx.send(ArtEvent::Cheats(n));
        }
        Err(e) => eprintln!("slot: cheats: {e:?}"),
    }
    let _ = tx.send(ArtEvent::Done { landed, missed });
}

/// The console covers: each disc or cart gets its real label, a cut from a photo or a title screen,
/// or is counted missed. A disc console's box goes to the front of the case, never on the disc. A blocked game is counted missed too (the run's "n of total" must reach its
/// total) but nothing is asked for it. False when the run is lost and must end at once.
#[allow(clippy::too_many_arguments)]
fn console_covers(
    root: &Path,
    consoles: &[Cart],
    replace: bool,
    cancelled: &dyn Fn() -> bool,
    fetch: &(dyn Fn(&str) -> Result<Vec<u8>, UpdateFail> + Sync),
    pin: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
    tx: &Sender<ArtEvent>,
    landed: &mut usize,
    missed: &mut Vec<String>,
) -> bool {
    let mut pass = fronts::Pass::default();
    let mut photos: Vec<(&'static str, cart_photos::PhotoIndex)> = Vec::new();
    'carts: for cart in consoles {
        if cancelled() {
            break;
        }
        if blocked::is_blocked(cart.platform, &cart.stem) {
            missed.push(cart.stem.clone());
            let _ = tx.send(ArtEvent::Missed {
                stem: cart.stem.clone(),
            });
            continue;
        }
        let front = match fronts::fetch(root, cart, &mut pass, &fetch, pin) {
            Ok(landed) => landed,
            Err(e) => {
                let _ = tx.send(ArtEvent::Failed(e));
                return false;
            }
        };
        // The run ends there, but the front that landed is told.
        let lost = |e: UpdateFail| {
            if front {
                let _ = tx.send(ArtEvent::BoxLanded {
                    stem: cart.stem.clone(),
                    platform: cart.platform,
                });
            }
            let _ = tx.send(ArtEvent::Failed(e));
            false
        };
        // Here for its front alone: its disc has its picture.
        let printed = cart.label.is_some() && !replace;
        // The set's real label scan first.
        let mut asked = |url: &str| fetch(url);
        let scan = match printed {
            true => Ok(None),
            false => floppy_set::label(root, cart, &mut asked),
        };
        match scan {
            Ok(Some(png)) => {
                let path = make::label_path(root, cart);
                if kept::write(root, cart, &png, replace).is_ok() {
                    *landed += 1;
                    let _ = tx.send(ArtEvent::Landed {
                        stem: cart.stem.clone(),
                        platform: cart.platform,
                        path,
                    });
                    continue 'carts;
                }
            }
            Ok(None) => {}
            Err(e) => return lost(e),
        }
        // A real label, cut from a picture of the cart itself, before any box.
        for spec in cart_photos::specs(cart).iter().filter(|_| !printed) {
            if !photos.iter().any(|(i, _)| *i == spec.index) {
                photos.push((spec.index, cart_photos::PhotoIndex::load(root, spec)));
            }
            let index = &photos
                .iter()
                .find(|(i, _)| *i == spec.index)
                .expect("loaded")
                .1;
            match cart_photos::fetch_label(root, cart, spec, index, replace, &fetch) {
                cart_photos::Cut::Saved(path) => {
                    *landed += 1;
                    let _ = tx.send(ArtEvent::Landed {
                        stem: cart.stem.clone(),
                        platform: cart.platform,
                        path,
                    });
                    continue 'carts;
                }
                cart_photos::Cut::NoMatch => {}
                cart_photos::Cut::Lost(e) => return lost(e),
            }
        }
        if front {
            *landed += 1;
            let _ = tx.send(ArtEvent::BoxLanded {
                stem: cart.stem.clone(),
                platform: cart.platform,
            });
            continue;
        }
        // A cart takes its real label or none: a box squeezed onto it looks wrong. (The PSP's
        // UMD falls back on a title screen.)
        if matches!(
            cart.platform,
            Platform::Nes
                | Platform::Snes
                | Platform::Md
                | Platform::Sms
                | Platform::Gg
                | Platform::NeoGeo
                | Platform::Ps1
                | Platform::Dc
        ) {
            missed.push(cart.stem.clone());
            let _ = tx.send(ArtEvent::Missed {
                stem: cart.stem.clone(),
            });
            continue;
        }
        let names = pass
            .lists
            .entry(cart.platform)
            .or_insert_with(|| covers::names(root, cart.platform, &fetch).ok());
        let got = match names {
            Some(names) => covers::fetch_one(root, cart, names, replace, &fetch),
            None => covers::Got::Missed,
        };
        match got {
            covers::Got::Landed(path) => {
                *landed += 1;
                let _ = tx.send(ArtEvent::Landed {
                    stem: cart.stem.clone(),
                    platform: cart.platform,
                    path,
                });
            }
            covers::Got::Missed => {
                missed.push(cart.stem.clone());
                let _ = tx.send(ArtEvent::Missed {
                    stem: cart.stem.clone(),
                });
            }
            covers::Got::Lost(e) => {
                let _ = tx.send(ArtEvent::Failed(e));
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod console_covers_tests {
    use super::*;
    use std::sync::mpsc::channel;

    const BLOCKED: &str = "Metal Gear Solid - Special Missions (Europe) (En,Fr,De,Es,It)";

    fn disc(stem: &str) -> Cart {
        Cart {
            platform: Platform::Ps1,
            stem: stem.into(),
            rom: PathBuf::from("/nonexistent/disc.cue"),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn a_blocked_disc_is_counted_missed_and_nothing_is_asked() {
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let fetch = |_: &str| {
            asked.fetch_add(1, Ordering::SeqCst);
            Err(UpdateFail::Download)
        };
        let (tx, rx) = channel();
        let (mut landed, mut missed) = (0, Vec::new());
        let ok = console_covers(
            Path::new("/nonexistent"),
            &[disc(BLOCKED)],
            false,
            &|| false,
            &fetch,
            &fetch,
            &tx,
            &mut landed,
            &mut missed,
        );
        assert!(ok);
        assert_eq!(asked.load(Ordering::SeqCst), 0, "no source may be tried");
        assert_eq!((landed, missed), (0, vec![BLOCKED.to_string()]));
        let events: Vec<ArtEvent> = rx.try_iter().collect();
        assert_eq!(
            events,
            vec![ArtEvent::Missed {
                stem: BLOCKED.into()
            }]
        );
    }

    #[test]
    fn a_batch_gets_the_sets_front_before_asking_libretro() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = disc("Alundra");
        let fetch = |url: &str| match url.strip_prefix(floppy_set::FLOPPY_ART) {
            Some("fronts/PS1.json") => Err(UpdateFail::Download),
            Some("PS1.json") => Ok(br#"{"Alundra":{"box":"files/ab/front.webp"}}"#.to_vec()),
            Some("files/ab/front.webp") => Ok(crate::cart_workers_tests::png_of((60, 60))),
            _ => panic!("unexpected request: {url}"),
        };
        let (tx, rx) = channel();
        let (mut landed, mut missed) = (0, Vec::new());
        let one = std::slice::from_ref(&game);
        assert!(console_covers(
            d.path(),
            one,
            false,
            &|| false,
            &fetch,
            &fetch,
            &tx,
            &mut landed,
            &mut missed
        ));
        assert_eq!(
            rx.try_recv(),
            Ok(ArtEvent::BoxLanded {
                stem: game.stem,
                platform: Platform::Ps1
            })
        );
    }

    /// The box goes to the case, never on the disc; and a disc the player chose is left alone, the
    /// run replacing the others or not.
    #[test]
    fn a_disc_game_gets_its_front_and_its_disc_is_never_a_box() {
        let _alone = floppy_set::alone_with_the_set();
        for own in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let mut game = disc("Alundra (Europe)");
            let label = make::label_path(d.path(), &game);
            if own {
                std::fs::create_dir_all(label.parent().unwrap()).unwrap();
                std::fs::write(&label, b"theirs").unwrap();
                game.label = Some(label.clone());
            }
            let png = crate::cart_workers_tests::png_of((60, 60));
            let fetch = |url: &str| match url {
                _ if url.ends_with("PlayStation/Named_Boxarts/.index") => Ok(b"Alundra (USA).png\n".to_vec()),
                _ if url.ends_with("Alundra%20%28USA%29.png") => Ok(png.clone()),
                _ => Err(UpdateFail::Download),
            };
            let (tx, rx) = channel();
            let (mut landed, mut missed) = (0, Vec::new());
            let mut run = |game: &Cart| {
                console_covers(d.path(), std::slice::from_ref(game), false, &|| false, &fetch, &fetch, &tx, &mut landed, &mut missed)
            };
            assert!(run(&game));
            let front = ArtEvent::BoxLanded { stem: game.stem.clone(), platform: Platform::Ps1 };
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), [front]);
            assert_eq!((landed, missed), (1, vec![]));
            assert_eq!(std::fs::read(fronts::path(d.path(), &game)).unwrap(), png);
            assert_eq!(std::fs::read(&label).ok().as_deref(), own.then_some(&b"theirs"[..]));
        }
    }

    #[test]
    fn a_front_that_landed_before_the_network_went_is_told() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let game = disc("Alundra (Europe)");
        let png = crate::cart_workers_tests::png_of((60, 60));
        let fetch = |url: &str| match url {
            _ if url.ends_with("Named_Boxarts/.index") => Ok(b"Alundra (Europe).png\n".to_vec()),
            _ if url.contains("Named_Boxarts") => Ok(png.clone()),
            _ if url.ends_with("PS1.json") => {
                Ok(br#"{"Alundra (Europe)":{"region":"eu","support-texture":"files/ab/a.png"}}"#.to_vec())
            }
            _ => Err(UpdateFail::Offline),
        };
        let (tx, rx) = channel();
        let (mut landed, mut missed) = (0, Vec::new());
        let one = std::slice::from_ref(&game);
        assert!(!console_covers(d.path(), one, false, &|| false, &fetch, &fetch, &tx, &mut landed, &mut missed));
        let front = ArtEvent::BoxLanded { stem: game.stem.clone(), platform: Platform::Ps1 };
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [front, ArtEvent::Failed(UpdateFail::Offline)]);
    }

    #[test]
    fn a_disc_after_the_blocked_one_still_asks_its_sources() {
        let _alone = floppy_set::alone_with_the_set();
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let fetch = |_: &str| {
            asked.fetch_add(1, Ordering::SeqCst);
            Err(UpdateFail::Offline)
        };
        let (tx, rx) = channel();
        let (mut landed, mut missed) = (0, Vec::new());
        console_covers(
            Path::new("/nonexistent"),
            &[disc(BLOCKED), disc("Vagrant Story (USA) (v1.1)")],
            false,
            &|| false,
            &fetch,
            &fetch,
            &tx,
            &mut landed,
            &mut missed,
        );
        assert!(
            asked.load(Ordering::SeqCst) > 0,
            "the other disc asks the set"
        );
        let events: Vec<ArtEvent> = rx.try_iter().collect();
        assert_eq!(
            events[0],
            ArtEvent::Missed {
                stem: BLOCKED.into()
            }
        );
        assert_eq!(missed.first().map(String::as_str), Some(BLOCKED));
        assert_eq!(missed.len(), 2, "the next disc is counted too");
    }

    fn png_of(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w8 = enc.write_header().unwrap();
        w8.write_image_data(&rgb.repeat((w * h) as usize)).unwrap();
        w8.finish().unwrap();
        out
    }

    #[test]
    fn a_replaced_nes_label_is_not_served_from_the_cache_learned_at_boot() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let rom_bytes: Vec<u8> = (0..0x3000u32).map(|i| (i * 13) as u8).collect();
        let rom_path = root.join("Games/NES/A.nes");
        std::fs::create_dir_all(rom_path.parent().unwrap()).unwrap();
        std::fs::write(&rom_path, &rom_bytes).unwrap();
        let label = root.join("Labels/NES/A.png");
        std::fs::create_dir_all(label.parent().unwrap()).unwrap();
        std::fs::write(&label, png_of(120, 200, [200, 10, 10])).unwrap();
        let cart = Cart {
            platform: Platform::Nes,
            stem: "A".into(),
            rom: rom_path,
            label: Some(label.clone()),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        // Boot: the label dates are learned, the shelf caches the old label.
        crate::label_cache::learn_stamps(root);
        let old = crate::label_cache::label_art(root, &cart).unwrap();
        // Tools, Replace the pictures: the set's scan is written over the label.
        let crc = crc32fast::hash(&rom_bytes);
        let set = format!(r#"{{"{crc:08x}":{{"support-texture":"files/ab/a.png"}}}}"#);
        let fetch = |url: &str| match url.strip_prefix(floppy_set::FLOPPY_ART) {
            Some("NES.json") => Ok(set.clone().into_bytes()),
            Some("files/ab/a.png") => Ok(png_of(365, 600, [10, 10, 200])),
            _ => Err(UpdateFail::Download),
        };
        let (tx, _rx) = channel();
        let (mut landed, mut missed) = (0, Vec::new());
        assert!(console_covers(
            root,
            std::slice::from_ref(&cart),
            true,
            &|| false,
            &fetch,
            &fetch,
            &tx,
            &mut landed,
            &mut missed,
        ));
        assert_eq!((landed, missed.len()), (1, 0), "the new scan did not land");
        // Back on the shelf: the face is drawn again.
        let served = crate::label_cache::label_art(root, &cart).unwrap();
        let _ = std::fs::remove_file(crate::label_cache::cache_path(root, &cart));
        let truth = crate::label_cache::label_art(root, &cart).unwrap();
        assert_ne!(old, truth, "the new scan draws the same face");
        assert!(
            served == truth,
            "the shelf served the old label from the cache"
        );
    }

    /// On the card (FAT) `a.png` and `A.png` are one file: the label written for `A.nes`
    /// replaces the old one, which must not be retired after it.
    #[test]
    fn a_replaced_label_named_in_another_case_is_kept_and_redrawn() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::write(root.join("x"), b"").unwrap();
        let one_file = root.join("X").exists();
        let rom_bytes: Vec<u8> = (0..0x3000u32).map(|i| (i * 17) as u8).collect();
        let rom_path = root.join("Games/NES/A.nes");
        std::fs::create_dir_all(rom_path.parent().unwrap()).unwrap();
        std::fs::write(&rom_path, &rom_bytes).unwrap();
        let label = root.join("Labels/NES/a.png");
        std::fs::create_dir_all(label.parent().unwrap()).unwrap();
        std::fs::write(&label, png_of(120, 200, [200, 10, 10])).unwrap();
        let cart = Cart {
            platform: Platform::Nes,
            stem: "A".into(),
            rom: rom_path,
            label: Some(label.clone()),
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        crate::label_cache::learn_stamps(root);
        crate::label_cache::label_art(root, &cart).unwrap();
        let crc = crc32fast::hash(&rom_bytes);
        let set = format!(r#"{{"{crc:08x}":{{"support-texture":"files/ab/a.png"}}}}"#);
        let fetch = |url: &str| match url.strip_prefix(floppy_set::FLOPPY_ART) {
            Some("NES.json") => Ok(set.clone().into_bytes()),
            Some("files/ab/a.png") => Ok(png_of(365, 600, [10, 10, 200])),
            _ => Err(UpdateFail::Download),
        };
        let (tx, _rx) = channel();
        let (mut landed, mut missed) = (0, Vec::new());
        assert!(console_covers(
            root,
            std::slice::from_ref(&cart),
            true,
            &|| false,
            &fetch,
            &fetch,
            &tx,
            &mut landed,
            &mut missed,
        ));
        assert_eq!((landed, missed.len()), (1, 0), "the new scan did not land");
        let written = make::label_path(root, &cart);
        assert!(
            written.is_file(),
            "the new label was retired with the old one"
        );
        // Where case tells names apart (Linux on ext4), a.png was another file: it goes.
        let shelved = match one_file {
            true => cart,
            false => {
                assert!(!label.exists(), "the old label was left beside the new one");
                Cart {
                    label: Some(written),
                    ..cart
                }
            }
        };
        let served = crate::label_cache::label_art(root, &shelved).unwrap();
        assert_eq!(
            &served[..3],
            &[10, 10, 200],
            "the shelf served the old label"
        );
    }
}

fn run_boxes(root: &Path, cancel: &AtomicBool, tx: &Sender<ArtEvent>) {
    if update::clock_is_wrong(update::now_unix()) {
        let _ = tx.send(ArtEvent::Failed(UpdateFail::Clock));
        return;
    }
    if let Err(e) = update::wait_online() {
        let _ = tx.send(ArtEvent::Failed(e));
        return;
    }
    let agent = update::agent(update::DOWNLOAD_TIMEOUT);
    match load_index(root, &mut get_index) {
        Ok(index) => fetch_box_art_with(
            root,
            &index,
            &|url| fetch_art(&agent, url),
            &|| cancel.load(Ordering::SeqCst),
            &mut |e| {
                let _ = tx.send(e);
            },
        ),
        Err(e) => {
            let _ = tx.send(ArtEvent::Failed(e));
        }
    }
}

/// The game's label from the one source the player picked, over the network.
pub fn find_label(root: &Path, cart: &Cart, from: Source) -> Result<Option<Vec<u8>>, UpdateFail> {
    if update::clock_is_wrong(update::now_unix()) {
        return Err(UpdateFail::Clock);
    }
    let agent = update::agent(update::DOWNLOAD_TIMEOUT);
    let index = || load_index(root, &mut get_index);
    // A server that refuses is not one without the picture.
    let fetch = |url: &str| fetch_or(&agent, url, UpdateFail::Bad);
    super::choices::find(root, cart, from, &index, &fetch)
}

pub fn fetch_label(root: &Path, cart: &Cart) -> Result<bool, UpdateFail> {
    if update::clock_is_wrong(update::now_unix()) {
        return Err(UpdateFail::Clock);
    }
    let agent = update::agent(update::DOWNLOAD_TIMEOUT);
    let index = load_index(root, &mut get_index)?;
    let pin = |url: &str| front_fetch::get(&agent, url);
    let front = fronts::complete(root, cart, &|url| fetch_art(&agent, url), &pin);
    let made = label_for(root, cart, Kind::Real, &index, &mut |url| {
        fetch_art(&agent, url)
    })?;
    let Some(png) = made else {
        return Ok(front);
    };
    let path = make::label_path(root, cart);
    kept::write(root, cart, &png, true).map_err(|_| UpdateFail::Space)?;
    let mut labeled = cart.clone();
    labeled.label = Some(path);
    let _ = std::fs::remove_file(crate::label_cache::cache_path(root, &labeled));
    let _ = crate::label_cache::label_art(root, &labeled);
    Ok(true)
}

/// The most an art download may weigh: labels, boxes, photos, the art index and the folder
/// lists of the thumbnail servers. The biggest seen is a GitHub folder tree of about 5 MB (the
/// art index is 2.3 MB, a floppy-art set 1.3 MB, a label webp under 0.4 MB), so a body past
/// three times that is no art and is dropped before it fills the console's memory. A body must
/// stay under the bound: one of exactly this size is dropped too.
const ART_DOWNLOAD_LIMIT: u64 = 16 * 1024 * 1024;

/// A body read that failed: one past the bound is that picture or list missing (the next one is
/// tried), anything else the connection lost (`lost`).
pub(super) fn body_fail(e: &std::io::Error, lost: UpdateFail) -> UpdateFail {
    let too_big = e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
        .is_some_and(|inner| matches!(inner, ureq::Error::BodyExceedsLimit(_)));
    match too_big {
        true => UpdateFail::Download,
        false => lost,
    }
}

fn fetch_art(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, UpdateFail> {
    fetch_or(agent, url, UpdateFail::Download)
}

/// `refused` is what an answer other than "not found" counts as.
fn fetch_or(agent: &ureq::Agent, url: &str, refused: UpdateFail) -> Result<Vec<u8>, UpdateFail> {
    let response = match agent.get(url).call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404 | 410)) => return Err(UpdateFail::Download),
        Err(ureq::Error::StatusCode(_)) => return Err(refused),
        Err(e) => return Err(update::request_fail(&e)),
    };
    let mut body = Vec::new();
    response
        .into_body()
        .into_with_config()
        .limit(ART_DOWNLOAD_LIMIT)
        .reader()
        .read_to_end(&mut body)
        .map_err(|e| body_fail(&e, UpdateFail::Offline))?;
    Ok(body)
}

fn get_index(etag: Option<&str>) -> Result<IndexFetch, UpdateFail> {
    let mut request = update::agent(update::API_TIMEOUT).get(format!("{ART_BASE}index.json"));
    if let Some(t) = etag {
        request = request.header("If-None-Match", t);
    }
    let response = match request.call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(304)) => return Ok(IndexFetch::NotModified),
        Err(e) => return Err(update::request_fail(&e)),
    };
    if response.status() == 304 {
        return Ok(IndexFetch::NotModified);
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut body = Vec::new();
    response
        .into_body()
        .into_with_config()
        .limit(ART_DOWNLOAD_LIMIT)
        .reader()
        .read_to_end(&mut body)
        .map_err(|e| body_fail(&e, UpdateFail::Download))?;
    Ok(IndexFetch::Fresh { body, etag })
}

#[cfg(test)]
mod blocked_tests {
    use super::*;

    fn disc(stem: &str) -> Cart {
        Cart {
            platform: Platform::Ps1,
            stem: stem.into(),
            rom: PathBuf::from("/nonexistent/disc.cue"),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn a_blocked_disc_asks_no_source_at_all() {
        let _alone = floppy_set::alone_with_the_set();
        let index = ArtIndex::parse("{}").expect("empty index");
        let asked = std::cell::Cell::new(0);
        let mut fetch = |_: &str| {
            asked.set(asked.get() + 1);
            Err(UpdateFail::Download)
        };
        let cart = disc("Metal Gear Solid - Special Missions (Europe) (En,Fr,De,Es,It)");
        let made = label_for(
            Path::new("/nonexistent"),
            &cart,
            Kind::Real,
            &index,
            &mut fetch,
        );
        assert!(matches!(made, Ok(None)));
        assert_eq!(asked.get(), 0, "no source may be tried");
        // Control: a disc that is not blocked does ask the set.
        let other = disc("Vagrant Story (USA) (v1.1)");
        let _ = label_for(
            Path::new("/nonexistent"),
            &other,
            Kind::Real,
            &index,
            &mut fetch,
        );
        assert!(asked.get() > 0);
    }

    #[test]
    fn a_home_console_game_the_set_does_not_know_is_not_read_whole() {
        let _alone = floppy_set::alone_with_the_set();
        let index = ArtIndex::parse("{}").expect("empty index");
        for (platform, hashed) in [
            (Platform::Ps1, false),
            (Platform::Psp, false),
            (Platform::NeoGeo, false),
            (Platform::Gba, true),
        ] {
            let d = tempfile::tempdir().unwrap();
            let mut cart = disc("Game");
            cart.platform = platform;
            cart.rom = d.path().join("game");
            std::fs::write(&cart.rom, b"rom").unwrap();
            let made = label_for(d.path(), &cart, Kind::Real, &index, &mut |_| {
                Err(UpdateFail::Download)
            });
            assert!(matches!(made, Ok(None)));
            // Every hash is kept there.
            let kept = d.path().join("Cache/art/crc.txt").exists();
            assert_eq!(kept, hashed, "{platform:?}");
        }
    }

    #[test]
    fn a_blocked_disc_gets_nothing_in_the_studio_either() {
        let asked = std::cell::Cell::new(0);
        let fetch = |_: &str| {
            asked.set(asked.get() + 1);
            Err(UpdateFail::Download)
        };
        let cart = disc("Metal Gear Solid - Special Missions (Europe) (En,Fr,De,Es,It)");
        let art = console_studio_art_with(Path::new("/nonexistent"), &cart, &fetch);
        assert_eq!(asked.get(), 0, "no source may be tried");
        assert!(art.failed.is_none());
    }
}

#[cfg(test)]
mod download_limit_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    /// A local server answering one request with a body of `len` zero bytes.
    fn serve(len: u64) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                line.clear();
            }
            let mut out = &stream;
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
            let _ = out.write_all(head.as_bytes());
            let chunk = [0u8; 64 * 1024];
            let mut left = len;
            while left > 0 {
                let n = left.min(chunk.len() as u64) as usize;
                if out.write_all(&chunk[..n]).is_err() {
                    return;
                }
                left -= n as u64;
            }
        });
        format!("http://{addr}/label.webp")
    }

    #[test]
    fn an_art_body_past_the_bound_is_dropped() {
        let agent = update::agent(Duration::from_secs(60));
        let url = serve(ART_DOWNLOAD_LIMIT + 1);
        // Missing art, not a lost connection: the batch goes on with the next game.
        assert!(matches!(fetch_art(&agent, &url), Err(UpdateFail::Download)));
    }

    #[test]
    fn an_art_body_under_the_bound_lands() {
        let agent = update::agent(Duration::from_secs(60));
        let url = serve(ART_DOWNLOAD_LIMIT - 1);
        let body = fetch_art(&agent, &url).expect("a body under the bound is kept");
        assert_eq!(body.len() as u64, ART_DOWNLOAD_LIMIT - 1);
    }
}
