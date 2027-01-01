//! The words shown when a game cannot start: what is missing, by its exact name, and where to
//! put it. Three lines in the middle of the screen, gone by themselves or at the next press.

use slot_gfx::Canvas;
use slot_store::Blocker;

use crate::hud::HUD_INK;
use crate::icon::{haloed, HALO_PX};
use crate::{lettering, text, CartFace};

/// How long the notice stays: time to read a file's name and a folder's.
pub const NOTICE_HOLD_MS: crate::hud::Millis = 8_000;

pub const NOTICE_W: u32 = 560;
const TITLE_H: u32 = 44;
const TITLE_PX: f32 = 32.0;
const TITLE_MIN_PX: f32 = 20.0;
const LINE_H: u32 = 30;
const LINE_PX: f32 = 20.0;
const LINE_MIN_PX: f32 = 12.0;
/// Kept clear on each side of the widest line.
const SIDE: f32 = 8.0;

/// What the screen says of a game that cannot start. `title` and `advice` are English, put in
/// the player's language as they are drawn; `named` is a file's own name and stays as it is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LaunchNotice {
    pub title: String,
    pub named: String,
    pub advice: String,
}

impl LaunchNotice {
    /// The notice for a PC game on a BaseOS that does not tell it which device is the pad.
    pub fn old_baseos(game: &str) -> LaunchNotice {
        LaunchNotice {
            title: "BaseOS is too old".into(),
            named: game.into(),
            advice: "Install BaseOS 1.6.0 or newer".into(),
        }
    }

    /// The notice for a game that saves by itself, on a card with no room for its save.
    pub fn card_full(game: &str) -> LaunchNotice {
        LaunchNotice {
            title: "This game can't be saved".into(),
            named: game.into(),
            advice: "Free some space, or try again to play".into(),
        }
    }

    /// The same on a card that takes no write.
    pub fn card_locked(game: &str) -> LaunchNotice {
        LaunchNotice {
            advice: "The card is read only. Try again to play".into(),
            ..LaunchNotice::card_full(game)
        }
    }

    fn patch(title: &str, file: &str, advice: &str) -> LaunchNotice {
        LaunchNotice {
            title: title.into(),
            named: file.into(),
            advice: advice.into(),
        }
    }

    /// The notice for a patch made for other bytes than this original's.
    pub fn patch_other_version(file: &str) -> LaunchNotice {
        let advice = "Use the version of the game it was made for";
        LaunchNotice::patch("This patch is for another version", file, advice)
    }

    /// The notice for a patch that is not the one its author made.
    pub fn patch_damaged(file: &str) -> LaunchNotice {
        LaunchNotice::patch("This patch is damaged", file, "Copy it to the card again")
    }

    /// The notice for a patch whose game the console's memory cannot hold.
    pub fn patch_too_big(file: &str) -> LaunchNotice {
        LaunchNotice::patch("This patch is too big", file, "The game it makes won't fit in memory")
    }

    /// The notice for a patch past what is read of one.
    pub fn patch_too_heavy(file: &str) -> LaunchNotice {
        LaunchNotice::patch("This patch is too big", file, "A patch can be 32 MB at most")
    }

    /// The notice for a patch whose game is kept on the card, which has no room for it.
    pub fn patch_card_full(file: &str) -> LaunchNotice {
        LaunchNotice::patch("Card is full", file, "Free some space for the game it makes")
    }

    /// The same on a card that takes no write.
    pub fn patch_card_locked(file: &str) -> LaunchNotice {
        LaunchNotice::patch("This game can't be made", file, "The card can't be written")
    }

    /// The notice for what [`slot_store::check_game`] found: the first of them by name, the
    /// others counted. None when nothing keeps the game from starting.
    pub fn of(blockers: &[Blocker]) -> Option<LaunchNotice> {
        let missing = blockers
            .iter()
            .filter(|b| !matches!(b, Blocker::Unreadable { .. }))
            .count();
        let put_in = |folder: &str| match missing {
            1 => format!("Put it in {folder}"),
            _ => format!("Put them in {folder}"),
        };
        let (named, advice) = match blockers.first()? {
            Blocker::Bios { any_of, folder } => (either(any_of), put_in(folder)),
            Blocker::CueFile { file, folder, .. } => (file.clone(), put_in(folder)),
            Blocker::PortFile { file, folder } => (file.clone(), put_in(folder)),
            Blocker::M3uDisc { disc, folder, .. } => (disc.clone(), put_in(folder)),
            Blocker::Unreadable { file, .. } => {
                return Some(LaunchNotice {
                    title: "This file can't be read".into(),
                    named: file.clone(),
                    advice: "Copy it to the card again".into(),
                });
            }
        };
        let title = match missing {
            1 => "A file is missing".to_string(),
            n => format!("{n} files are missing"),
        };
        Some(LaunchNotice {
            title,
            named,
            advice,
        })
    }
}

/// "neogeo.zip or aes.zip": any one of them will do.
fn either(names: &[&str]) -> String {
    let or = match crate::i18n::lang() {
        crate::i18n::Lang::Fr => " ou ",
        crate::i18n::Lang::En => " or ",
    };
    names.join(or)
}

fn widest(font: &fontdue::Font, layout: &text::Layout) -> f32 {
    layout
        .lines
        .iter()
        .map(|l| lettering::width(font, layout, l))
        .fold(0.0, f32::max)
}

/// The most of a name's start and of its end that are ever laid out: a name read from a
/// sheet can be any length, and the line holds some forty letters.
const HEAD_MAX: usize = 64;
const TAIL_MAX: usize = 24;
const TAIL_MIN: usize = 10;

/// The file's name on one line at full size. Too long, it is cut in the middle: its end says
/// which disc and which track ("FINAL FANTASY VII - INT...(TRACK 02).BIN"), so the end stays.
fn named_line(font: &fontdue::Font, named: &str) -> text::Layout {
    let room = NOTICE_W as f32 - 2.0 * SIDE;
    // Laid out with room to spare, then measured: fitting would cut the end of it.
    let set = |said: &str| lettering::fit_verbatim(font, said, f32::MAX, 1, LINE_PX, LINE_PX);
    let chars: Vec<char> = named.chars().collect();
    if chars.len() <= HEAD_MAX + TAIL_MAX {
        let whole = set(named);
        if widest(font, &whole) <= room {
            return whole;
        }
    }
    // From its last bracket when that is near the end, else its last few letters.
    let tail_from = chars
        .iter()
        .rposition(|c| *c == '(')
        .filter(|at| chars.len() - at <= TAIL_MAX)
        .unwrap_or(chars.len().saturating_sub(TAIL_MIN));
    let tail: String = chars[tail_from..].iter().collect();
    let mut head: Vec<char> = chars[..tail_from.min(HEAD_MAX)].to_vec();
    loop {
        let start: String = head.iter().collect();
        let layout = set(&format!("{}...{tail}", start.trim_end()));
        if widest(font, &layout) <= room || head.pop().is_none() {
            return layout;
        }
    }
}

fn layouts(font: &fontdue::Font, notice: &LaunchNotice) -> [text::Layout; 3] {
    let room = NOTICE_W as f32 - 2.0 * SIDE;
    [
        lettering::fit(font, &notice.title, room, 1, TITLE_PX, TITLE_MIN_PX),
        named_line(font, &notice.named),
        lettering::fit(font, &notice.advice, room, 1, LINE_PX, LINE_MIN_PX),
    ]
}

/// The three lines as they are drawn, in the player's language, cut where they had to be.
pub fn launch_notice_lines(notice: &LaunchNotice) -> [String; 3] {
    let Some(font) = text::label_font() else {
        return Default::default();
    };
    layouts(font, notice).map(|l| l.lines.join(" "))
}

/// The widest of the three lines, in screen pixels.
pub fn launch_notice_ink_width(notice: &LaunchNotice) -> f32 {
    let Some(font) = text::label_font() else {
        return 0.0;
    };
    layouts(font, notice)
        .iter()
        .map(|l| widest(font, l))
        .fold(0.0, f32::max)
}

pub fn launch_notice_box() -> (u32, u32) {
    (NOTICE_W + 2 * HALO_PX, TITLE_H + 2 * LINE_H + 2 * HALO_PX)
}

/// The capitals sit low in their rows: the face goes up by this much, and its ink is then as
/// far from the top of the band as from its bottom.
const INK_RISE: f32 = 2.0;

/// Where the notice sits: the middle of the screen, whatever its width.
pub fn launch_notice_rect(canvas: Canvas) -> (f32, f32, f32, f32) {
    let (w, h) = launch_notice_box();
    let (w, h) = (w as f32, h as f32);
    let y = ((canvas.h - h) / 2.0).round() - INK_RISE;
    (canvas.centred(w).round(), y, w, h)
}

pub fn launch_notice_face(notice: &LaunchNotice) -> CartFace {
    let Some(font) = text::label_font() else {
        return CartFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let [title, named, advice] = layouts(font, notice);
    let mut cov = text::coverage(NOTICE_W, TITLE_H, &title);
    cov.extend(text::coverage(NOTICE_W, LINE_H, &named));
    cov.extend(text::coverage(NOTICE_W, LINE_H, &advice));
    haloed(&cov, NOTICE_W, TITLE_H + 2 * LINE_H, HUD_INK)
}
