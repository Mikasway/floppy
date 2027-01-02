//! Floppy's own label set (github.com/Mikasway/floppy-art): real label scans and logos from
//! ScreenScraper (CC BY-NC-SA 4.0), one index per system mapping a dump's CRC32 (a Neo Geo
//! set's name, a disc game's file name) to its pictures. Asked first for every cart; the older
//! sources stay behind it for what it doesn't hold. The disc and DS pictures come cut already
//! and are passed as they are.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use slot_store::{Cart, Platform};

use super::disc_key;
use super::make;
use super::rom;
use super::source::{self, Source};
use crate::update::UpdateFail;

pub const FLOPPY_ART: &str = "https://raw.githubusercontent.com/Mikasway/floppy-art/main/";
const CACHE: &str = "Cache/art/floppy";
/// An index read from the set is kept this long before it is asked for again.
const FRESH: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failed ask, the cached copy (or nothing) is used this long before trying again.
const BACKOFF: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetEntry {
    pub front: Option<String>,
    pub real: Option<String>,
    pub logo: Option<String>,
    pub region: Option<String>,
}

#[derive(Default)]
pub struct SetIndex {
    by_key: HashMap<String, SetEntry>,
}

impl SetIndex {
    pub fn parse(json: &str) -> Option<SetIndex> {
        let Value::Object(map) = serde_json::from_str::<Value>(json).ok()? else {
            return None;
        };
        let path = |raw: &Value, k: &str| {
            raw[k]
                .as_str()
                .filter(|p| safe_path(p))
                .map(str::to_string)
        };
        let by_key = map
            .iter()
            .map(|(key, raw)| {
                let entry = SetEntry {
                    front: path(raw, "box"),
                    real: path(raw, "support-texture"),
                    logo: path(raw, "wheel"),
                    region: raw["region"].as_str().and_then(source::region_code),
                };
                (key.to_ascii_lowercase(), entry)
            })
            .filter(|(_, e)| e.real.is_some() || e.logo.is_some() || e.front.is_some())
            .collect();
        Some(SetIndex { by_key })
    }

    pub fn get(&self, key: &str) -> Option<&SetEntry> {
        self.by_key.get(&key.to_ascii_lowercase())
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

/// Only the set's own picture paths: `files/ab/<hex>.webp`, nothing that climbs out of it.
fn safe_path(p: &str) -> bool {
    p.starts_with("files/")
        && !p.contains("..")
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-'))
}

/// The set's name for a system, or None where it holds nothing (the GBA video).
pub fn system(platform: Platform) -> Option<&'static str> {
    Some(match platform {
        Platform::Gb => "GB",
        Platform::Gbc => "GBC",
        Platform::Gba => "GBA",
        Platform::Nes => "NES",
        Platform::Snes => "SNES",
        Platform::Md => "MD",
        Platform::Sms => "SMS",
        Platform::Gg => "GG",
        Platform::NeoGeo => "NEOGEO",
        Platform::Ps1 => "PS1",
        Platform::Dc => "DC",
        Platform::Psp => "PSP",
        #[cfg(feature = "nds")]
        Platform::Nds => "NDS",
        _ => return None,
    })
}

pub(super) struct Loaded<T> {
    at: Instant,
    /// How long `index` is used before the set is asked again: FRESH after a good ask, BACKOFF
    /// after a failed one. Kept apart from `at` so no Instant is ever moved back: an Instant
    /// counts from boot, and stepping one back six hours panics on a console up for less.
    wait: Duration,
    pub(super) index: Option<Arc<T>>,
}

impl<T> Loaded<T> {
    pub(super) fn new(at: Instant, got: bool, index: Option<Arc<T>>) -> Loaded<T> {
        let wait = if got { FRESH } else { BACKOFF };
        Loaded { at, wait, index }
    }

    /// True once the set is to be asked again.
    pub(super) fn due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) >= self.wait
    }
}

static LOADED: Mutex<Vec<(&'static str, Loaded<SetIndex>)>> = Mutex::new(Vec::new());

/// For a test that asks the set: held for the whole test, so no other such test runs beside it,
/// and it starts with no index kept. A failed ask keeps its None for the backoff, and a test
/// running alongside would get that None instead of asking its own set. Taken once per test: a
/// second call in the same test waits forever.
#[cfg(test)]
pub(crate) fn alone_with_the_set() -> std::sync::MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    let guard = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    super::front_list::forget();
    guard
}

/// The player asks: a set that did not answer a moment ago is asked again.
pub fn ask_again(platform: Platform) {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    loaded.retain(|(s, l)| Some(*s) != system(platform) || l.index.is_some());
}

/// Whether the last ask gave the system's index, or a copy of it was kept.
pub fn reached(platform: Platform) -> bool {
    let loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    loaded.iter().any(|(s, l)| Some(*s) == system(platform) && l.index.is_some())
}

/// A system's index: fresh from the set, else the copy kept from the last time, else None.
fn index(
    root: &Path,
    system: &'static str,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Option<Arc<SetIndex>> {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, l)) = loaded.iter().find(|(s, _)| *s == system) {
        if !l.due(Instant::now()) {
            return l.index.clone();
        }
    }
    let cached = root.join(CACHE).join(format!("{system}.json"));
    let fresh = fetch(&format!("{FLOPPY_ART}{system}.json"))
        .ok()
        .and_then(|body| {
            let index = SetIndex::parse(std::str::from_utf8(&body).ok()?)?;
            if let Some(dir) = cached.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = make::write_replacing(&cached, &body);
            Some(index)
        });
    let got = fresh.is_some();
    let index = fresh
        .or_else(|| SetIndex::parse(&std::fs::read_to_string(&cached).ok()?))
        .map(Arc::new);
    // A kept copy is used after a failed ask, but the set is asked again after the backoff.
    loaded.retain(|(s, _)| *s != system);
    loaded.push((system, Loaded::new(Instant::now(), got, index.clone())));
    index
}

/// CRC32 of a dump without its header (iNES's 16 bytes, a copier's 512), when it has one: the
/// set lists home carts as No-Intro does, headerless.
fn bare_crc(path: &Path) -> Option<u32> {
    slot_store::archive::with_rom(path, |file, len, _| {
        let mut head = [0u8; 16];
        file.read_exact(&mut head)?;
        let skip = match (&head[..4] == b"NES\x1a", len % 0x2000 == 512) {
            (true, _) => 16,
            (false, true) => 512,
            _ => return Ok(None),
        };
        // The first 16 bytes are read already; a copier's header has 496 more.
        if skip > head.len() {
            let mut rest = vec![0u8; skip - head.len()];
            file.read_exact(&mut rest)?;
        }
        let mut hasher = crc32fast::Hasher::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                return Ok(Some(hasher.finalize()));
            }
            hasher.update(&buf[..n]);
        }
    })
    .ok()
    .flatten()
}

/// The keys a cart is looked up by, best first.
fn keys(root: &Path, cart: &Cart, index: &SetIndex) -> Vec<String> {
    if disc_key::is_disc(cart.platform) {
        return vec![cart.stem.clone()];
    }
    if cart.platform == Platform::NeoGeo {
        let name = cart.stem.to_ascii_lowercase();
        let parent = (name.len().saturating_sub(3).max(3)..name.len())
            .rev()
            .map(|end| name.get(..end).unwrap_or_default().to_string())
            .find(|p| index.get(p).is_some());
        return std::iter::once(name).chain(parent).collect();
    }
    let mut keys = Vec::new();
    if let Ok(crc) = rom::cached_crc(root, &cart.rom) {
        keys.push(format!("{crc:08x}"));
    }
    if matches!(cart.platform, Platform::Nes | Platform::Snes) {
        if let Some(crc) = bare_crc(&cart.rom) {
            keys.push(format!("{crc:08x}"));
        }
    }
    keys
}

/// A box uses the disc's index and file stem, but never supplies its label.
pub fn front(
    root: &Path,
    cart: &Cart,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    let Some(index) = system(cart.platform).and_then(|s| index(root, s, fetch)) else {
        return Ok(None);
    };
    let Some(entry) = index.get(&cart.stem) else {
        return Ok(None);
    };
    let Some(path) = &entry.front else {
        return Ok(None);
    };
    let front = picture(fetch, path)?.and_then(|bytes| cut_png(&bytes));
    if let Some(png) = &front {
        source::note(root, png, Source::Floppy, entry.region.as_deref());
    }
    Ok(front)
}

/// The cart's label made from the set: its real scan, else one made from its logo. None when the
/// set has neither; Err only when the network went away.
pub fn label(
    root: &Path,
    cart: &Cart,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    let Some(system) = system(cart.platform) else {
        return Ok(None);
    };
    let Some(index) = index(root, system, fetch) else {
        return Ok(None);
    };
    let Some(entry) = keys(root, cart, &index)
        .iter()
        .find_map(|k| index.get(k))
        .cloned()
    else {
        return Ok(None);
    };
    let note = |png: &[u8]| source::note(root, png, Source::Floppy, entry.region.as_deref());
    if let Some(path) = &entry.real {
        if let Some(png) = picture(fetch, path)?.and_then(|b| real(&b, cart.platform)) {
            note(&png);
            return Ok(Some(png));
        }
    }
    if let Some(path) = &entry.logo {
        if let Some(png) = picture(fetch, path)?
            .and_then(|b| make::logo_label(&b, None, &cart.stem, cart.platform))
        {
            note(&png);
            return Ok(Some(png));
        }
    }
    Ok(None)
}

/// The set's disc and DS pictures come cut to their label already: kept as they are, only made
/// a PNG. The others keep their scan's shape, cropped once to their mould's well on screen.
fn real(scan: &[u8], platform: Platform) -> Option<Vec<u8>> {
    #[cfg(feature = "nds")]
    let cut = disc_key::is_disc(platform) || platform == Platform::Nds;
    #[cfg(not(feature = "nds"))]
    let cut = disc_key::is_disc(platform);
    if !cut {
        return make::real_label(scan, platform);
    }
    cut_png(scan)
}

fn cut_png(scan: &[u8]) -> Option<Vec<u8>> {
    if scan.len() > MAX_CUT_BYTES || !header_fits(scan) {
        return None;
    }
    make::as_png(scan)
        .map(Cow::into_owned)
        .filter(|png| png_fits(png))
}

/// A picture kept as it is stays under this, as the file fetched and on each side of the PNG:
/// the largest label (PSP's) is 1280 wide.
const MAX_CUT_BYTES: usize = 2 * 1024 * 1024;
const MAX_CUT_SIDE: u32 = 2048;

/// Only a PNG or a webp is kept as it is (the set ships webp): its size is read from its header,
/// before any pixel is decoded. Anything else (a JPEG's header is not read) is refused.
fn header_fits(scan: &[u8]) -> bool {
    if !scan.starts_with(b"RIFF") {
        return png_fits(scan);
    }
    image_webp::WebPDecoder::new(std::io::Cursor::new(scan))
        .is_ok_and(|d| d.dimensions().0 <= MAX_CUT_SIDE && d.dimensions().1 <= MAX_CUT_SIDE)
}

/// A PNG whose header's width and height (bytes 16 to 24) stay within the bound.
fn png_fits(png: &[u8]) -> bool {
    let side = |at: usize| {
        png.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let fits = |side: Option<u32>| side.is_some_and(|s| s <= MAX_CUT_SIDE);
    png.starts_with(b"\x89PNG\r\n\x1a\n") && fits(side(16)) && fits(side(20))
}

fn picture(
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, UpdateFail>,
    path: &str,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    match fetch(&format!("{FLOPPY_ART}{path}")) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e @ (UpdateFail::Offline | UpdateFail::Clock | UpdateFail::NoWifi)) => Err(e),
        Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_keeps_only_the_sets_own_paths_and_ignores_case() {
        let index = SetIndex::parse(
            r#"{"0006612D":{"support-texture":"files/15/ab.webp","wheel":"files/56/cd.webp","region":"us"},
                "00000001":{"support-texture":"../../etc/passwd"},
                "mslug":{"wheel":"files/aa/ee.webp"},
                "Box":{"box":"files/aa/b.webp"},
                "Bad":{"box":"files/../b.webp"},
                "0010B680":{}}"#,
        )
        .expect("parses");
        assert!(index.get("Box").is_some());
        assert!(index.get("Bad").is_none());
        assert_eq!(index.len(), 3);
        let e = index.get("0006612d").expect("found in lower case");
        assert_eq!(e.real.as_deref(), Some("files/15/ab.webp"));
        assert_eq!(e.logo.as_deref(), Some("files/56/cd.webp"));
        assert!(index.get("00000001").is_none(), "a path out of the set is refused");
        assert_eq!(
            index.get("MSLUG").and_then(|e| e.logo.as_deref()),
            Some("files/aa/ee.webp")
        );
    }

    #[test]
    fn every_system_but_the_gba_video_has_a_set() {
        assert_eq!(system(Platform::Nes), Some("NES"));
        assert_eq!(system(Platform::NeoGeo), Some("NEOGEO"));
        assert_eq!(system(Platform::Ps1), Some("PS1"));
        assert_eq!(system(Platform::Psp), Some("PSP"));
        #[cfg(feature = "nds")]
        assert_eq!(system(Platform::Nds), Some("NDS"));
        let without: Vec<Platform> = Platform::ALL
            .into_iter()
            .filter(|p| system(*p).is_none())
            .collect();
        assert_eq!(without, vec![Platform::Gbav, Platform::Tic80, Platform::Port]);
    }

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 3, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[7u8; 3 * 2 * 4])
                .unwrap();
        }
        out
    }

    #[test]
    fn a_disc_is_known_by_its_file_name_and_its_picture_kept_as_it_is() {
        let _alone = alone_with_the_set();
        let root = std::env::temp_dir().join(format!("floppy-set-disc-{}", std::process::id()));
        let dir = root.join("Roms/PS1");
        std::fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("Vagrant Story (USA) (v1.1).chd");
        std::fs::write(&rom, b"not a disc image").unwrap();
        let cart = Cart {
            platform: Platform::Ps1,
            stem: "Vagrant Story (USA) (v1.1)".into(),
            rom,
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let json = r#"{"Vagrant Story (USA) (v1.1)":{"region":"us","support-texture":"files/ab/cd.webp"}}"#;
        let index = SetIndex::parse(json).unwrap();
        assert_eq!(
            keys(&root, &cart, &index),
            vec!["Vagrant Story (USA) (v1.1)"]
        );

        let png = tiny_png();
        let mut asked = Vec::new();
        let mut fetch = |url: &str| -> Result<Vec<u8>, UpdateFail> {
            asked.push(url.to_string());
            match url.strip_prefix(FLOPPY_ART) {
                Some("PS1.json") => Ok(json.as_bytes().to_vec()),
                Some("files/ab/cd.webp") => Ok(png.clone()),
                _ => Err(UpdateFail::Download),
            }
        };
        let made = label(&root, &cart, &mut fetch).unwrap();
        assert_eq!(
            made.as_deref(),
            Some(&png[..]),
            "passed through, not refitted"
        );
        assert!(asked.iter().all(|u| u.starts_with(FLOPPY_ART)));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The cut platforms: the discs, and the DS when it is built.
    fn cut_platforms() -> Vec<Platform> {
        #[allow(unused_mut)]
        let mut cut = vec![Platform::Ps1, Platform::Psp];
        #[cfg(feature = "nds")]
        cut.push(Platform::Nds);
        cut
    }

    #[test]
    fn a_disc_picture_that_is_no_image_is_refused() {
        let png = tiny_png();
        for p in cut_platforms() {
            assert_eq!(real(b"<html>not found</html>", p), None, "{p:?}");
            assert_eq!(real(&png, p).as_deref(), Some(&png[..]), "{p:?}");
        }
        assert_ne!(real(&png, Platform::Gba).as_deref(), Some(&png[..]));
    }

    /// A 2x2 lossless RGBA webp: red, half green, clear blue, quarter white.
    const TINY_WEBP: [u8; 56] = [
        0x52, 0x49, 0x46, 0x46, 0x30, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x4c, 0x24, 0x00, 0x00, 0x00, 0x2f, 0x01, 0x40, 0x00, 0x10, 0x1f, 0x30, 0xff, 0x02, 0x82,
        0x22, 0xff, 0x47, 0xdb, 0x7f, 0x81, 0x00, 0x21, 0x8d, 0xff, 0x28, 0x41, 0xec, 0x26, 0x42,
        0x4d, 0xdb, 0x06, 0x2c, 0x7e, 0x93, 0x8e, 0x88, 0xfe, 0xc7, 0x01,
    ];

    #[test]
    fn a_disc_webp_becomes_an_rgba_png_with_its_alpha() {
        for p in cut_platforms() {
            let png = real(&TINY_WEBP, p).expect("decoded");
            let mut reader = png::Decoder::new(std::io::Cursor::new(&png))
                .read_info()
                .unwrap();
            let mut pixels = vec![0; reader.output_buffer_size()];
            let info = reader.next_frame(&mut pixels).unwrap();
            assert_eq!(info.color_type, png::ColorType::Rgba, "{p:?}");
            assert_eq!((info.width, info.height), (2, 2));
            let alpha: Vec<u8> = pixels.chunks(4).map(|px| px[3]).collect();
            assert_eq!(alpha, vec![255, 128, 0, 64], "{p:?}");
        }
    }

    #[test]
    fn a_disc_picture_too_large_is_refused() {
        let mut wide = tiny_png();
        wide[16..20].copy_from_slice(&4096u32.to_be_bytes());
        let mut tall = tiny_png();
        tall[20..24].copy_from_slice(&2049u32.to_be_bytes());
        // The webp's header says 4096 wide: refused before a pixel is decoded.
        let mut huge_webp = TINY_WEBP;
        huge_webp[21..23].copy_from_slice(&[0xff, 0x4f]);
        let mut heavy = tiny_png();
        heavy.resize(MAX_CUT_BYTES + 1, 0);
        // A JPEG whose SOF0 says 4096 x 4096: refused for being a JPEG, never decoded.
        let jpeg = vec![
            0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x10, 0x00, 0x10, 0x00, 0x03, 0x01, 0x22,
            0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xd9,
        ];
        for p in cut_platforms() {
            for bad in [&wide, &tall, &heavy, &huge_webp.to_vec(), &jpeg] {
                assert_eq!(real(bad, p), None, "{p:?}");
            }
        }
        assert!(!header_fits(&huge_webp));
        assert!(!header_fits(&jpeg));
        assert!(header_fits(&TINY_WEBP));
        assert!(header_fits(&tiny_png()));
    }

    #[test]
    fn a_headered_nes_dump_is_also_known_by_its_headerless_crc() {
        let dir = std::env::temp_dir().join(format!("floppy-set-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body: Vec<u8> = (0..0x4000u32).map(|i| (i * 7) as u8).collect();
        let mut file = b"NES\x1a".to_vec();
        file.extend_from_slice(&[1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        file.extend_from_slice(&body);
        let rom = dir.join("game.nes");
        std::fs::write(&rom, &file).unwrap();
        assert_eq!(bare_crc(&rom), Some(crc32fast::hash(&body)));
        let plain = dir.join("plain.gb");
        std::fs::write(&plain, &body).unwrap();
        assert_eq!(bare_crc(&plain), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_ask_is_tried_again_after_the_backoff_without_moving_the_clock_back() {
        // Before, a failed ask stored `Instant::now() - FRESH + BACKOFF`, which panics on a
        // console up for less than six hours. Now the wait is kept beside an unmoved `at`.
        let at = Instant::now();
        let failed = Loaded::<SetIndex>::new(at, false, None);
        assert!(failed.at == at);
        assert!(!failed.due(at));
        assert!(!failed.due(at + BACKOFF - Duration::from_millis(1)));
        assert!(failed.due(at + BACKOFF));
        let good = Loaded::new(at, true, Some(Arc::new(SetIndex::default())));
        assert!(!good.due(at + BACKOFF));
        assert!(!good.due(at + FRESH - Duration::from_millis(1)));
        assert!(good.due(at + FRESH));
    }
}
