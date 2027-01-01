//! The cartridges patches add to the shelf: `Patches/<console>/<ROM name>/<patch name>.bps`
//! (or `.ups`, `.ips`) puts "<ROM name> [<patch name>]" beside the original. Everything Floppy keeps of a game goes
//! by its name, so the two never share a save, a state or a setting.
//!
//! A patched cartridge carries the original's file and a name that is not that file's: that is
//! how it is told apart, and why nothing may write to a cartridge's file.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use slot_store::{is_hidden, Cart, Platform, Visibility};

/// The formats read. A patch found in several is taken in the first of them: the last carries
/// no sum of the original it is for.
const FORMATS: [&str; 3] = ["bps", "ups", "ips"];
/// Patches read for one game, and folders for one console: the rest is left out, and said.
const PER_GAME: usize = 16;
const PER_CONSOLE: usize = 500;
/// Entries looked at in one folder, whatever they are.
const ENTRIES: usize = 4096;
/// The longest name a patched cartridge may have, in bytes: its saves and states add to it.
const NAME_MAX: usize = 200;

fn rom_stem(cart: &Cart) -> Option<&str> {
    cart.rom.file_stem()?.to_str()
}

/// The name of the original, when `cart` is a patched one.
fn original_stem(cart: &Cart) -> Option<&str> {
    let stem = rom_stem(cart)?;
    let patch = cart.stem.strip_prefix(stem)?.strip_prefix(" [")?;
    patch.ends_with(']').then_some(stem)
}

pub fn is_patched(cart: &Cart) -> bool {
    original_stem(cart).is_some()
}

/// What the achievements of `cart` are kept under, without a look at the card: its file, or
/// for a patched cartridge its own name beside it, where no file is.
pub fn game_key(cart: &Cart) -> PathBuf {
    match is_patched(cart) {
        true => cart.rom.with_file_name(&cart.stem),
        false => cart.rom.clone(),
    }
}

/// The file that is this very game, `None` for a patched cartridge: what is known of the
/// original's file (its sum) is not true of the patched game.
pub fn own_rom(cart: &Cart) -> Option<&Path> {
    (!is_patched(cart)).then_some(cart.rom.as_path())
}

/// The label a patched cartridge wears from its original, having none of its own.
pub fn borrowed_label(cart: &Cart) -> Option<&Path> {
    let label = cart.label.as_deref().filter(|_| is_patched(cart))?;
    let own = folded(label.file_stem()?.to_str()?) == folded(&cart.stem);
    (!own).then_some(label)
}

/// Hidden itself, or through its original: a game put out of a child's reach does not come
/// back by its patch.
pub fn hidden(visibility: &Visibility, cart: &Cart) -> bool {
    visibility.game_hidden(cart.platform, &cart.stem)
        || original_stem(cart).is_some_and(|stem| visibility.game_hidden(cart.platform, stem))
}

/// The place of `path` in [`FORMATS`], `None` when it is no patch.
fn format(path: &Path) -> Option<usize> {
    let ext = path.extension()?;
    FORMATS.iter().position(|f| ext.eq_ignore_ascii_case(f))
}

/// The entries of `dir` that `keep` takes, by format then name, `most` of them at most. Links
/// and hidden files are not followed.
fn listed(dir: &Path, most: usize, keep: impl Fn(&Path, std::fs::FileType) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .take(ENTRIES)
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| keep(&e.path(), t)))
        .map(|e| e.path())
        .filter(|p| !is_hidden(p))
        .collect();
    found.sort_by_cached_key(|p| (format(p), p.clone()));
    if found.len() > most {
        eprintln!("slot: patch: {}: {} left out", dir.display(), found.len() - most);
        found.truncate(most);
    }
    found
}

/// A name as the card tells it from another: whatever its case, and however its accents were
/// written by the computer it came from.
fn folded(name: &str) -> String {
    slot_store::cart_shell::key(name).to_lowercase()
}

/// The patch folders of a console, by the name of the game they are for.
fn folders(root: &Path, platform: Platform) -> HashMap<String, PathBuf> {
    let dir = root.join("Patches").join(platform.dir_name());
    let mut out = HashMap::new();
    for path in listed(&dir, PER_CONSOLE, |_, t| t.is_dir()) {
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            out.entry(folded(name)).or_insert(path);
        }
    }
    out
}

/// The cartridges a folder makes of `original`: their name, and their patch.
fn patched(folder: &Path, original: &str) -> Vec<(String, PathBuf)> {
    let patch = |p: &Path, t: std::fs::FileType| t.is_file() && format(p).is_some();
    let mut out = Vec::new();
    for path in listed(folder, PER_GAME, patch) {
        let name = path.file_stem().and_then(|n| n.to_str());
        let stem = name.map(|name| format!("{original} [{name}]"));
        // Lists keep one name a line.
        match stem.filter(|s| s.len() <= NAME_MAX && !s.contains(char::is_control)) {
            Some(stem) => out.push((stem, path)),
            None => eprintln!("slot: patch: {}: name too long or odd", path.display()),
        }
    }
    out
}

/// The consoles whose core takes one cartridge ROM: a disc or a port has no single file for a
/// patch to be made against.
fn has_cartridges(platform: Platform) -> bool {
    platform.takes_zip() || super::on_card::takes(platform)
}

/// Whether a patch can be made against the file of `cart`: a romset is several.
fn takes_patches(cart: &Cart) -> bool {
    has_cartridges(cart.platform)
        && (cart.platform.takes_zip() || !slot_store::archive::is_zip(&cart.rom))
}

/// Whether `cart`, a game of the card, has patches, found by its name.
pub fn has_patches(root: &Path, cart: &Cart) -> bool {
    takes_patches(cart)
        && folders(root, cart.platform)
            .get(&folded(&cart.stem))
            .is_some_and(|folder| !patched(folder, &cart.stem).is_empty())
}

/// The patch of a patched cartridge, looked for again on the card.
pub fn patch_of(root: &Path, cart: &Cart) -> Option<PathBuf> {
    let original = original_stem(cart)?;
    let folder = folders(root, cart.platform).remove(&folded(original))?;
    let mut found = patched(&folder, original).into_iter();
    found.find(|(stem, _)| *stem == cart.stem).map(|(_, path)| path)
}

/// `carts`, as [`slot_store::scan`] read them, and the cartridges their patches add.
pub fn with_patches(root: &Path, mut carts: Vec<Cart>) -> Vec<Cart> {
    let mut added = Vec::new();
    for platform in Platform::ALL.iter().copied().filter(|p| has_cartridges(*p)) {
        let folders = folders(root, platform);
        if folders.is_empty() {
            continue;
        }
        let here = || carts.iter().filter(|c| c.platform == platform);
        // A game already there by that name keeps it, and its saves.
        let mut taken: HashSet<String> = here().map(|c| folded(&c.stem)).collect();
        for cart in here().filter(|c| takes_patches(c)) {
            let Some(folder) = folders.get(&folded(&cart.stem)) else {
                continue;
            };
            for (stem, path) in patched(folder, &cart.stem) {
                if !taken.insert(folded(&stem)) {
                    eprintln!("slot: patch: {}: that name is taken", path.display());
                    continue;
                }
                added.push(Cart {
                    stem,
                    ..cart.clone()
                });
            }
        }
    }
    if added.is_empty() {
        return carts;
    }
    let shells = slot_store::cart_shell::load(root);
    let forms = slot_store::cart_form::Forms::load(root);
    for cart in &mut added {
        let labels = root.join("Labels").join(cart.platform.dir_name());
        let own = labels.join(format!("{}.png", cart.stem));
        if own.is_file() {
            cart.label = Some(own);
        }
        if let Some(shell) = shells.get(&slot_store::cart_shell::key(&cart.stem)) {
            cart.shell = slot_store::with_form(Some(*shell), slot_store::form_of(cart.shell));
        }
        // Without a choice of its own, it has its original's form.
        if let Some(form) = forms.get(cart.platform, &cart.stem) {
            cart.shell = slot_store::with_form(cart.shell, form);
        }
    }
    carts.append(&mut added);
    slot_store::settle(&mut carts);
    carts
}
