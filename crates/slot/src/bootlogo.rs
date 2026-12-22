use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const CARD_LOGO: &str = "System/bootlogo.bmp";
pub const USER_LOGO: &str = "Config/bootlogo.bmp";
pub const INSTALLED_COPY: &str = "Cache/bootlogo.installed";
const LOGO: &str = "bootlogo.bmp";
const ORIGINAL: &str = "bootlogo.baseos.bmp";
const PARTITION: &str = "boot-resource";
const MOUNT: &str = "/tmp/slot-boot-resource";

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    Same,
    Installed,
    Invalid,
}

pub struct Bmp {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

pub fn size(bmp: &[u8]) -> Option<(usize, usize)> {
    if bmp.get(0..2)? != b"BM" || u32_at(bmp, 14)? < 40 {
        return None;
    }
    let w = u32_at(bmp, 18)? as i32;
    let h = u32_at(bmp, 22)? as i32;
    let (w, h) = (w.unsigned_abs() as usize, h.unsigned_abs() as usize);
    ((1..=4096).contains(&w) && (1..=4096).contains(&h)).then_some((w, h))
}

pub fn decode(bmp: &[u8]) -> Option<Bmp> {
    let (width, height) = size(bmp)?;
    if u16_at(bmp, 28)? != 24 || u32_at(bmp, 30)? != 0 {
        return None;
    }
    let top_down = (u32_at(bmp, 22)? as i32) < 0;
    let offset = u32_at(bmp, 10)? as usize;
    let stride = (width * 3 + 3) & !3;
    let data = bmp.get(offset..offset + stride * height)?;
    let mut rgb = Vec::with_capacity(width * height);
    for y in 0..height {
        let row = if top_down { y } else { height - 1 - y };
        for px in data[row * stride..].chunks_exact(3).take(width) {
            rgb.push([px[2], px[1], px[0]]);
        }
    }
    Some(Bmp { width, height, rgb })
}

pub fn encode(img: &Bmp) -> Vec<u8> {
    let stride = (img.width * 3 + 3) & !3;
    let data = stride * img.height;
    let mut out = Vec::with_capacity(54 + data);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + data) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(img.width as i32).to_le_bytes());
    out.extend_from_slice(&(img.height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..img.height).rev() {
        for c in &img.rgb[y * img.width..(y + 1) * img.width] {
            out.extend_from_slice(&[c[2], c[1], c[0]]);
        }
        out.resize(out.len() + stride - img.width * 3, 0);
    }
    out
}

fn turned(img: &Bmp) -> Bmp {
    let (w, h) = (img.height, img.width);
    let mut rgb = vec![[0; 3]; w * h];
    for y in 0..img.height {
        for x in 0..img.width {
            rgb[(img.width - 1 - x) * w + y] = img.rgb[y * img.width + x];
        }
    }
    Bmp {
        width: w,
        height: h,
        rgb,
    }
}

pub fn compose(wordmark: &Bmp, (width, height): (usize, usize)) -> Option<Bmp> {
    let turned_mark;
    let mark = if height > width {
        turned_mark = turned(wordmark);
        &turned_mark
    } else {
        wordmark
    };
    if mark.width > width || mark.height > height {
        return None;
    }
    let mut rgb = vec![*mark.rgb.first()?; width * height];
    let (x0, y0) = ((width - mark.width) / 2, (height - mark.height) / 2);
    for y in 0..mark.height {
        let at = (y0 + y) * width + x0;
        rgb[at..at + mark.width].copy_from_slice(&mark.rgb[y * mark.width..(y + 1) * mark.width]);
    }
    Some(Bmp { width, height, rgb })
}

/// A whole picture for the boot screen: turned like the wordmark on a portrait panel, scaled
/// with whole source pixels so pixel art stays sharp, until it covers the panel, then centred
/// and cropped.
pub fn cover(picture: &Bmp, (width, height): (usize, usize)) -> Option<Bmp> {
    let turned_picture;
    let pic = if height > width {
        turned_picture = turned(picture);
        &turned_picture
    } else {
        picture
    };
    if pic.width == 0 || pic.height == 0 || width == 0 || height == 0 {
        return None;
    }
    let scale = f64::max(
        width as f64 / pic.width as f64,
        height as f64 / pic.height as f64,
    );
    let ox = (pic.width as f64 * scale - width as f64) / 2.0;
    let oy = (pic.height as f64 * scale - height as f64) / 2.0;
    let mut rgb = Vec::with_capacity(width * height);
    for y in 0..height {
        let sy = (((y as f64 + 0.5 + oy) / scale) as usize).min(pic.height - 1);
        for x in 0..width {
            let sx = (((x as f64 + 0.5 + ox) / scale) as usize).min(pic.width - 1);
            rgb.push(pic.rgb[sy * pic.width + sx]);
        }
    }
    Some(Bmp { width, height, rgb })
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Logo {
    Exact(Vec<u8>),
    Wordmark(Vec<u8>),
    /// A boot screen from System/Bootscreens, fitted to the panel.
    Picture(Vec<u8>),
    /// The logo BaseOS shipped, kept aside the first time slot wrote its own.
    Original,
}

/// Shipped boot screens: 24-bit bmps of any size, picked by name in the menu.
pub const SCREENS: &str = "System/Bootscreens";
/// The boot screen setting that puts BaseOS's own logo back.
pub const ORIGINAL_SCREEN: &str = "original";

/// The boot screens a player adds: outside System/, which an update replaces whole.
pub const OWN_SCREENS: &str = "Bootscreens";

/// The boot screens on the card, the player's and slot's, by name, sorted.
pub fn screens(card: &Path) -> Vec<String> {
    let mut names: Vec<String> = [OWN_SCREENS, SCREENS]
        .iter()
        .flat_map(|dir| fs::read_dir(card.join(dir)).into_iter().flatten().flatten())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (stem, ext) = name.rsplit_once('.')?;
            (ext.eq_ignore_ascii_case("bmp") && !stem.is_empty() && !stem.starts_with('.'))
                .then(|| stem.to_string())
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// A boot screen's file: the player's own first, then the one slot ships.
fn screen_file(card: &Path, name: &str) -> Option<std::path::PathBuf> {
    [OWN_SCREENS, SCREENS]
        .iter()
        .map(|dir| card.join(dir).join(format!("{name}.bmp")))
        .find(|p| p.is_file())
}

struct Plan {
    logo: Vec<u8>,
    current: Option<Vec<u8>>,
    original: Option<Vec<u8>>,
}

fn built(logo: &Logo, current: Option<&[u8]>, original: Option<&[u8]>) -> Option<Vec<u8>> {
    match logo {
        Logo::Exact(bytes) => Some(bytes.clone()),
        Logo::Wordmark(bytes) => {
            let mark = decode(bytes)?;
            let panel = original.or(current).and_then(size)?;
            compose(&mark, panel).map(|b| encode(&b))
        }
        Logo::Picture(bytes) => {
            let picture = decode(bytes)?;
            let panel = original.or(current).and_then(size)?;
            cover(&picture, panel).map(|b| encode(&b))
        }
        Logo::Original => original.or(current).map(<[u8]>::to_vec),
    }
}

fn plan(logo: &Logo, dir: &Path) -> Result<Plan, Outcome> {
    let current = fs::read(dir.join(LOGO)).ok();
    let original = fs::read(dir.join(ORIGINAL)).ok();
    let logo = built(logo, current.as_deref(), original.as_deref()).ok_or(Outcome::Invalid)?;
    if current.as_deref() == Some(&logo[..]) {
        return Err(Outcome::Same);
    }
    Ok(Plan {
        logo,
        current,
        original,
    })
}

pub fn pending(logo: &Logo, dir: &Path) -> Option<Outcome> {
    plan(logo, dir).err()
}

pub fn install(logo: &Logo, dir: &Path) -> io::Result<Outcome> {
    let Plan {
        logo,
        current,
        original,
    } = match plan(logo, dir) {
        Ok(plan) => plan,
        Err(outcome) => return Ok(outcome),
    };
    if let Some(current) = &current {
        if original.is_none() {
            replace(dir, ORIGINAL, current)?;
        }
        if current.len() == logo.len() {
            overwrite(dir, LOGO, &logo)?;
            return Ok(Outcome::Installed);
        }
    }
    replace(dir, LOGO, &logo)?;
    Ok(Outcome::Installed)
}

fn overwrite(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let mut f = fs::OpenOptions::new().write(true).open(dir.join(name))?;
    f.write_all(bytes)?;
    f.sync_all()
}

fn replace(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = dir.join("bootlogo.tmp");
    let mut f = File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, dir.join(name))?;
    // The rename is made durable by syncing the folder it happened in. Only Unix opens a folder
    // as a file: the console is the one place a boot logo is ever installed.
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

pub fn chosen(card: &Path) -> Option<Logo> {
    if let Ok(logo) = fs::read(card.join(USER_LOGO)) {
        return Some(Logo::Exact(logo));
    }
    if let Some(logo) = picked(card) {
        return Some(logo);
    }
    let shipped = fs::read(card.join(CARD_LOGO)).ok()?;
    if decode(&shipped).is_none() {
        eprintln!("slot: bootlogo: {CARD_LOGO} is not a 24-bit bmp, skipping it");
        return None;
    }
    Some(Logo::Wordmark(shipped))
}

/// The boot screen picked in the menu; none, or one gone from the card, means slot's wordmark.
fn picked(card: &Path) -> Option<Logo> {
    let name = slot_store::read_slot_state(card).boot_screen;
    if name.is_empty() {
        return None;
    }
    if name == ORIGINAL_SCREEN {
        return Some(Logo::Original);
    }
    let path = screen_file(card, &name)?;
    let bytes = fs::read(&path).ok()?;
    if decode(&bytes).is_none() {
        eprintln!(
            "slot: bootlogo: {} is not a 24-bit bmp, skipping it",
            path.display()
        );
        return None;
    }
    Some(Logo::Picture(bytes))
}

pub fn remember(card: &Path) {
    let user = card.join(USER_LOGO);
    let source = if user.is_file() {
        user
    } else {
        card.join(CARD_LOGO)
    };
    let Ok(logo) = fs::read(source) else {
        return;
    };
    let copy = card.join(INSTALLED_COPY);
    let (Some(dir), Some(name)) = (copy.parent(), copy.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    if let Err(e) = fs::create_dir_all(dir).and_then(|_| replace(dir, name, &logo)) {
        eprintln!("slot: bootlogo: could not keep the installed copy: {e}");
    }
}

pub fn refresh(card: &Path) {
    // The menu refreshes on every change; two at once would share the one mount point.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(logo) = chosen(card) else {
        return;
    };
    let Some(device) = partition(PARTITION) else {
        eprintln!("slot: bootlogo: no {PARTITION} partition");
        return;
    };
    if fs::create_dir_all(MOUNT).is_err()
        || !run("mount", &["-t", "vfat", "-o", "ro,noatime", &device, MOUNT])
    {
        eprintln!("slot: bootlogo: could not mount {device}");
        return;
    }
    match pending(&logo, Path::new(MOUNT)) {
        Some(Outcome::Invalid) => eprintln!("slot: bootlogo: no logo fits this panel, left alone"),
        Some(_) => {}
        None if !run("mount", &["-o", "remount,rw,noatime", MOUNT]) => {
            eprintln!("slot: bootlogo: could not remount {device} to write the logo")
        }
        None => match install(&logo, Path::new(MOUNT)) {
            Ok(Outcome::Installed) => eprintln!("slot: bootlogo: installed"),
            Ok(_) => {}
            Err(e) => eprintln!("slot: bootlogo: {e}"),
        },
    }
    if !run("umount", &[MOUNT]) {
        eprintln!("slot: bootlogo: could not unmount {MOUNT}");
    }
}

fn partition(name: &str) -> Option<String> {
    for entry in fs::read_dir("/sys/class/block").ok()?.flatten() {
        let uevent = fs::read_to_string(entry.path().join("uevent")).unwrap_or_default();
        if uevent.lines().any(|l| l == format!("PARTNAME={name}")) {
            return Some(
                PathBuf::from("/dev")
                    .join(entry.file_name())
                    .display()
                    .to_string(),
            );
        }
    }
    None
}

fn run(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}
