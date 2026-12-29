//! The game a patched cartridge plays, made in memory from the original and its patch, then
//! left in the temporary folder for the core, as a ROM taken out of a .zip is. The card is only
//! read, but for a console whose games are too heavy for the memory ([`super::on_card`]). When it cannot be made, the original is never played in its place.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use slot_store::{archive, plain_file, Blocker, Cart, Platform};
use slot_ui::LaunchNotice;

use super::bps::{self, Refusal, MAX_GAME};
use super::{header, ips, on_card, shelf, ups};

/// The heaviest patch that is read.
const MAX_PATCH: u64 = 32 * 1024 * 1024;

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn unreadable(file: String) -> LaunchNotice {
    LaunchNotice::of(&[Blocker::Unreadable {
        file: file.clone(),
        folder: String::new(),
    }])
    .unwrap_or_else(|| LaunchNotice::patch_damaged(&file))
}

/// The original and its extension, out of its .zip if it is in one. `None` past the bound.
fn original(rom: &Path) -> io::Result<Option<(Vec<u8>, String)>> {
    archive::with_rom(rom, |bytes, len, name| {
        if len > MAX_GAME as u64 {
            return Ok(None);
        }
        // One byte more than it says it weighs, so a file that lies is seen and stays bounded.
        let mut out = Vec::new();
        out.try_reserve_exact(len as usize + 1)?;
        bytes.take(len + 1).read_to_end(&mut out)?;
        if out.len() as u64 != len {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let ext = Path::new(name).extension().and_then(|e| e.to_str());
        Ok(Some((out, ext.unwrap_or("rom").to_owned())))
    })
}

/// The game `patch` makes of `rom`, whatever its format: its first bytes tell.
fn made(platform: Platform, rom: &[u8], patch: &[u8]) -> Result<Vec<u8>, Refusal> {
    if patch.starts_with(b"PATCH") {
        let game = ips::apply(rom, patch)?;
        return match header::kept(platform, rom, &game) {
            true => Ok(game),
            false => Err(Refusal::OtherVersion),
        };
    }
    let apply = match patch.starts_with(b"UPS1") {
        true => ups::apply,
        false => bps::apply,
    };
    // Its sum says whether the patch was made for the ROM without a copier's header: an IPS
    // patch has none, and would be a guess.
    match (apply(rom, patch), header::without_copier(platform, rom)) {
        (Err(Refusal::OtherVersion), Some(bare)) => apply(bare, patch),
        (made, _) => made,
    }
}

/// The file to hand the core for `cart`, a patched cartridge, or what to say instead. A game
/// that takes a while is given up once `stop` is set.
pub fn playable(
    root: &Path,
    cart: &Cart,
    dir: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf, LaunchNotice> {
    let Some(path) = shelf::patch_of(root, cart) else {
        eprintln!("slot: patch: the patch of {} is gone", cart.stem);
        return Err(unreadable(cart.stem.clone()));
    };
    let said = file_name(&path);
    let refused = |why: Refusal| {
        eprintln!("slot: patch: {}: {why:?}", path.display());
        match why {
            Refusal::Damaged => LaunchNotice::patch_damaged(&said),
            Refusal::OtherVersion => LaunchNotice::patch_other_version(&said),
            Refusal::TooBig => LaunchNotice::patch_too_big(&said),
            Refusal::CardFull => LaunchNotice::patch_card_full(&said),
            Refusal::CardLocked => LaunchNotice::patch_card_locked(&said),
            // Nobody waits for it any more.
            Refusal::Unreadable | Refusal::Stopped => unreadable(file_name(&cart.rom)),
        }
    };
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_PATCH) {
        eprintln!("slot: patch: {}: past {MAX_PATCH} bytes", path.display());
        return Err(LaunchNotice::patch_too_heavy(&said));
    }
    let patch = plain_file::read(&path, MAX_PATCH).map_err(|e| {
        eprintln!("slot: patch: {}: {e}", path.display());
        unreadable(said.clone())
    })?;
    if on_card::takes(cart.platform) {
        return on_card::playable(root, cart, &patch, stop).map_err(refused);
    }
    let (rom, ext) = original(&cart.rom)
        .map_err(|e| {
            eprintln!("slot: patch: {}: {e}", cart.rom.display());
            unreadable(file_name(&cart.rom))
        })?
        .ok_or_else(|| refused(Refusal::TooBig))?;
    let game = made(cart.platform, &rom, &patch).map_err(refused)?;
    drop((rom, patch));
    archive::write_playable(&mut &game[..], &cart.stem, &ext, dir).map_err(|e| {
        // The temporary folder is in memory on the console: no room there is a game too big.
        eprintln!("slot: patch: could not leave {} for the core: {e}", cart.stem);
        // What was written of it would hold that memory until the next game.
        let _ = std::fs::remove_dir_all(dir);
        refused(Refusal::TooBig)
    })
}
