//! RetroAchievements on Floppy: the service that tracks games, what the shelf's trophy plate
//! shows for the selected game, the popups unlocks bring up and the sheet a game's menu opens.
//! The app holds one of these; the frontend turns what it shows into faces.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use slot_achievements::{Notice, NoticeKind, Service, Sheet};
use slot_gfx::TexId;
use slot_input::Millis;
use slot_retro::RetroCore;
use slot_store::{Cart, Platform};
use slot_ui::{SheetLine, SPARKLE_FRAMES};

pub type Face = (TexId, u32, u32);

/// How long a popup stays, sliding in and out at its ends.
pub const POPUP_MS: Millis = 4000;
pub const POPUP_SLIDE_MS: Millis = 250;
/// One frame of the completed game's sparkle.
pub const SPARKLE_MS: Millis = 90;
/// How long a sign-out waits for the service's workers before it gives up: an award the card
/// cannot take keeps the evaluator running.
pub const SIGN_OUT_WAIT_MS: Millis = 10_000;

/// Set by a sign-in or a sign-out on the console: the service starts again with the account.
static ACCOUNT_CHANGED: AtomicBool = AtomicBool::new(false);

pub fn account_changed() {
    ACCOUNT_CHANGED.store(true, Ordering::Release);
}

/// What the shelf's plate shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plate {
    pub unlocked: u32,
    pub total: u32,
    pub sparkle: Option<u32>,
}

/// One popup: an unlock or a completed game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    pub id: u64,
    pub badge: Option<PathBuf>,
    pub title: String,
    pub detail: String,
    /// An unlock's, "+10".
    pub points: Option<String>,
}

/// The open sheet and the row selected in it.
pub struct SheetView {
    pub sheet: Sheet,
    pub selected: usize,
    pub focused_since: Millis,
}

/// The faces the frontend made for the open sheet.
#[derive(Default)]
pub struct SheetFaces {
    pub header: Option<Face>,
    pub lines: Vec<SheetLine>,
    pub marks: Option<[Face; 2]>,
    pub description: Option<Face>,
}

#[derive(Default)]
pub struct Achievements {
    service: Option<Service>,
    root: Option<PathBuf>,
    plate: Option<Plate>,
    plate_face: Option<Face>,
    celebrating: Option<(PathBuf, Millis)>,
    asked: HashSet<PathBuf>,
    queue: VecDeque<Popup>,
    popup: Option<(Popup, Millis)>,
    popup_face: Option<Face>,
    next_popup: u64,
    sheet: Option<SheetView>,
    pub sheet_faces: SheetFaces,
    /// A sign-out asked on the console (when), waiting for the service's workers to stop.
    signing_out: Option<Millis>,
    /// How the last sign-out went, until the app takes it: `false` when a token stayed.
    signed_out: Option<bool>,
}

/// RetroAchievements console of a game on `platform`, if Floppy tracks it.
pub fn console_of(platform: Platform) -> Option<u32> {
    slot_achievements::console_for(platform)
}

/// What a game is followed by (its ROM on the card, a .zip's own path, or a patched game's own
/// name), and its console: a game played alone, on a core Floppy knows by name.
pub fn followed(cart: &Cart, named: bool, player: Option<u8>) -> Option<(u32, PathBuf)> {
    let console = console_of(cart.platform)?;
    (named && player.is_none()).then(|| (console, crate::patch::shelf::game_key(cart)))
}

impl Achievements {
    /// `core`, followed for the achievements of `cart` when it can be.
    pub fn wrap(
        &self,
        core: Box<dyn RetroCore>,
        cart: &Cart,
        named: bool,
        player: Option<u8>,
    ) -> Box<dyn RetroCore> {
        let followed = followed(cart, named, player);
        let (Some(service), Some((console, key))) = (&self.service, followed) else {
            return core;
        };
        // By the file the core is given: its original's would earn the original's.
        if crate::patch::shelf::is_patched(cart) {
            return service.wrap_made(core, console, key);
        }
        service.wrap(core, console, Some(key))
    }

    pub fn start(&mut self, root: &Path) {
        self.root = Some(root.to_path_buf());
        let version = crate::build_info::Build::current().version;
        self.service = Some(Service::start(root.to_path_buf(), version));
    }

    /// Leaves in `run` the achievements of a game handed over to PPSSPP, for psp.sh: nothing of the
    /// account is in it. Without them the game plays the same, and earns nothing.
    pub fn leave(&self, run: &Path, rom: &Path) {
        let to = run.join("slot-achievements");
        let _ = std::fs::remove_file(&to);
        let Some(text) = self.service.as_ref().and_then(|service| service.outside(rom)) else {
            return;
        };
        if let Err(e) = crate::loading_mark::write_new(&to, text) {
            eprintln!("slot: psp: no achievements for this game: {e}");
        }
    }

    pub fn service(&self) -> Option<&Service> {
        self.service.as_ref()
    }

    /// Signs out once the service's workers have stopped, so none writes the token back; the
    /// service then starts again with no account. [`Self::take_signed_out`] says how it went:
    /// past [`SIGN_OUT_WAIT_MS`] it gives up, nothing removed, and the service starts again.
    pub fn sign_out(&mut self, now: Millis) {
        self.signing_out = Some(now);
    }

    pub fn take_signed_out(&mut self) -> Option<bool> {
        self.signed_out.take()
    }

    /// Once a frame: Wi-Fi, a new account, notices into popups, the shelf's plate.
    pub fn tick(&mut self, now: Millis, online: bool, shelf_rom: Option<&Path>) {
        if self.signing_out.is_none() && ACCOUNT_CHANGED.swap(false, Ordering::AcqRel) {
            if let Some(root) = self.root.clone() {
                eprintln!("slot: achievements: account changed, starting again");
                self.asked.clear();
                self.start(&root);
            }
        }
        if let Some(asked) = self.signing_out {
            let root = self.root.clone();
            let said = root
                .as_deref()
                .zip(self.service.as_ref())
                .and_then(|(root, service)| service.sign_out_ready(root));
            if let (Some(gone), Some(root)) = (said, root) {
                eprintln!("slot: achievements: signed out, starting again");
                self.signing_out = None;
                self.signed_out = Some(gone);
                self.asked.clear();
                self.start(&root);
            } else if now.saturating_sub(asked) >= SIGN_OUT_WAIT_MS {
                eprintln!("slot: achievements: the workers never stopped, still signed in");
                self.signing_out = None;
                self.signed_out = Some(false);
                // The old service may be half stopped (its HTTP worker told to end): a new one
                // takes over, the old workers end as their channels close.
                if let Some(root) = self.root.clone() {
                    self.asked.clear();
                    self.start(&root);
                }
            }
        }
        let Some(service) = &self.service else {
            return;
        };
        service.set_online(online);
        while let Some(notice) = service.take_notice() {
            if let Some((badge, title, detail, points)) = said(notice) {
                self.next_popup += 1;
                self.queue.push_back(Popup {
                    id: self.next_popup,
                    badge,
                    title,
                    detail,
                    points,
                });
            }
        }
        if self
            .popup
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_sub(*at) >= POPUP_MS)
        {
            self.popup = None;
        }
        if self.popup.is_none() {
            self.popup = self.queue.pop_front().map(|p| (p, now));
            // The last popup's face must not show while the new one is drawn.
            self.popup_face = None;
        }
        self.plate = shelf_rom.and_then(|rom| {
            let progress = service.progress(rom)?;
            let complete = progress.total > 0 && progress.unlocked >= progress.total;
            if complete && !self.asked.contains(rom) {
                self.asked.insert(rom.to_path_buf());
                if service.celebrate(rom) {
                    self.celebrating = Some((rom.to_path_buf(), now));
                }
            }
            let sparkle = self
                .celebrating
                .as_ref()
                .filter(|(at, _)| at == rom)
                .map(|(_, since)| (now.saturating_sub(*since) / SPARKLE_MS) as u32)
                .filter(|frame| *frame < SPARKLE_FRAMES);
            Some(Plate {
                unlocked: progress.unlocked,
                total: progress.total,
                sparkle,
            })
        });
    }

    pub fn plate(&self) -> Option<Plate> {
        self.plate
    }

    pub fn plate_face(&self) -> Option<Face> {
        self.plate.and(self.plate_face)
    }

    pub fn set_plate_face(&mut self, face: Option<Face>) {
        self.plate_face = face;
    }

    /// For tests: the plate and its face as if the service had this progress for the cart
    /// browsed, until the next tick.
    #[doc(hidden)]
    pub fn pose_plate(&mut self, plate: Plate, face: Face) {
        self.plate = Some(plate);
        self.plate_face = Some(face);
    }

    pub fn popup(&self) -> Option<&Popup> {
        self.popup.as_ref().map(|(p, _)| p)
    }

    pub fn set_popup_face(&mut self, face: Option<Face>) {
        self.popup_face = face;
    }

    /// The popup's face and how far it has slid in, 0 to 1.
    pub fn popup_shown(&self, now: Millis) -> Option<(Face, f32)> {
        let (_, since) = self.popup.as_ref()?;
        let age = now.saturating_sub(*since);
        let left = POPUP_MS.saturating_sub(age);
        let edge = age.min(left).min(POPUP_SLIDE_MS) as f32 / POPUP_SLIDE_MS as f32;
        Some((self.popup_face?, edge))
    }

    /// Whether `rom` has achievements this account can see.
    pub fn has(&self, rom: &Path) -> bool {
        self.service
            .as_ref()
            .and_then(|s| s.progress(rom))
            .is_some()
    }

    /// Opens the sheet of `rom`'s game. False when it has none cached.
    pub fn open_sheet(&mut self, rom: &Path, now: Millis) -> bool {
        let Some(sheet) = self.service.as_ref().and_then(|s| s.sheet(rom)) else {
            return false;
        };
        self.sheet = Some(SheetView {
            sheet,
            selected: 0,
            focused_since: now,
        });
        true
    }

    pub fn close_sheet(&mut self) {
        self.sheet = None;
    }

    pub fn sheet(&self) -> Option<&SheetView> {
        self.sheet.as_ref()
    }

    /// Moves the sheet's selection by `by` rows, stopping at its ends (wrapping from an end).
    pub fn move_sheet(&mut self, by: i32, now: Millis) {
        let Some(view) = &mut self.sheet else {
            return;
        };
        let count = view.sheet.items.len() as i32;
        if count == 0 {
            return;
        }
        let at = view.selected as i32;
        let selected = match by {
            -1 | 1 => (at + by).rem_euclid(count),
            _ => (at + by).clamp(0, count - 1),
        } as usize;
        if selected != view.selected {
            view.selected = selected;
            view.focused_since = now;
        }
    }
}

/// What a popup says of `notice`: its badge, title and detail, and the points of an unlock.
/// Nothing as a game starts: its count and the other statuses stay in the log.
fn said(notice: Notice) -> Option<(Option<PathBuf>, String, String, Option<String>)> {
    match notice.kind {
        NoticeKind::Earned => {
            let (title, points) = split_points(&notice.title);
            let head = slot_ui::i18n::tr("Achievement!").into_owned();
            Some((notice.badge, head, title.to_string(), points.map(|p| format!("+{p}"))))
        }
        NoticeKind::Completed => {
            let detail = slot_ui::i18n::tr(&notice.detail).into_owned();
            Some((notice.badge, notice.title, detail, None))
        }
        NoticeKind::Status | NoticeKind::Synced { .. } => None,
    }
}

/// "Name (+10)" as the service titles an unlock: the name and its points.
fn split_points(title: &str) -> (&str, Option<u32>) {
    let Some(open) = title.rfind(" (+") else {
        return (title, None);
    };
    let points = title[open + 3..]
        .strip_suffix(')')
        .and_then(|p| p.parse().ok());
    match points {
        Some(p) => (&title[..open], Some(p)),
        None => (title, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A patched game has the original's file: followed by it, it would earn the original's.
    #[test]
    fn a_patched_game_is_followed_by_its_own_name_never_as_its_original() {
        let cart = |platform: Platform, stem: &str| Cart {
            platform,
            stem: stem.into(),
            rom: "Games/Emerald.gba".into(),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
            tags: Vec::new(),
        };
        let original = cart(Platform::Gba, "Emerald");
        assert_eq!(followed(&original, true, None), Some((5, original.rom.clone())));
        let patched = cart(Platform::Gba, "Emerald [FR v1.2]");
        let key = PathBuf::from("Games/Emerald [FR v1.2]");
        assert_eq!(followed(&patched, true, None), Some((5, key)));
        for cart in [&original, &patched] {
            assert_eq!(followed(cart, false, None), None, "a core nobody knows");
            assert_eq!(followed(cart, true, Some(0)), None, "a link game");
        }
        let disc = cart(Platform::Ps1, "Emerald");
        assert_eq!(followed(&disc, true, None), Some((12, disc.rom.clone())));
        let dreamcast = cart(Platform::Dc, "Dreamcast");
        assert_eq!(followed(&dreamcast, true, None), Some((40, dreamcast.rom.clone())));
        #[cfg(feature = "nds")]
        {
            let ds = cart(Platform::Nds, "DS");
            assert_eq!(followed(&ds, true, None), Some((18, ds.rom.clone())));
        }
        let umd = cart(Platform::Psp, "Emerald");
        assert_eq!(followed(&umd, true, None), Some((41, umd.rom.clone())));
        assert_eq!(followed(&cart(Platform::Gbav, "Emerald [FR]"), true, None), None);
    }

    #[test]
    fn a_game_starts_without_a_word_and_its_unlocks_are_said() {
        let notice = |kind, title: &str, detail: &str| Notice {
            badge: None,
            generation: 3,
            title: title.into(),
            detail: detail.into(),
            kind,
            award_id: None,
        };
        for title in ["Metroid Fusion", "Unsupported Game Version", "No achievements for this ROM"] {
            let count = "You have 23 of 94 achievements unlocked";
            assert_eq!(said(notice(NoticeKind::Status, title, count)), None, "{title}");
        }
        let earned = said(notice(NoticeKind::Earned, "Ring Master (+10)", "Beat it")).unwrap();
        assert_eq!((earned.1.as_str(), earned.2.as_str(), earned.3.as_deref()), ("Achievement!", "Ring Master", Some("+10")));
        let all = said(notice(NoticeKind::Completed, "Metroid Fusion", "All 94 achievements unlocked")).unwrap();
        assert_eq!((all.1.as_str(), all.3), ("Metroid Fusion", None));
    }

    #[test]
    fn an_unlock_title_splits_into_name_and_points() {
        assert_eq!(split_points("Ring Master (+10)"), ("Ring Master", Some(10)));
        assert_eq!(split_points("Plain"), ("Plain", None));
        assert_eq!(split_points("Odd (+x)"), ("Odd (+x)", None));
    }
}
