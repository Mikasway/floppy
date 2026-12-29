use slot_gfx::{Draw, TexId};

use crate::barcode::{code39, CODE39_NARROW, CODE39_WIDE};

/// The name on the sticker of a console BaseOS does not name.
pub(crate) const UNKNOWN: &str = "FLOPPY";

pub const STICKER_W: u32 = 660;
pub const STICKER_H: u32 = 228;

pub(crate) const BLACK: [u8; 3] = [0x23, 0x1f, 0x20];
pub(crate) const WHITE: [u8; 3] = [0xff, 0xff, 0xff];

pub const DC: char = '\u{2393}';

pub struct StickerFields<'a> {
    pub battery: Option<u8>,
    pub serial: &'a str,
    pub version: &'a str,
    pub baseos: Option<&'a str>,
    /// The system `baseos` is the version of.
    pub os: &'a str,
    /// What BaseOS calls the console; empty when it says nothing.
    pub model: &'a str,
    /// The panel, in pixels.
    pub screen: Option<(u32, u32)>,
}

/// Who makes Floppy, and what they bring to it: ahead of everyone it builds on.
pub const MAKERS: [&str; 2] = ["FLOPPY BY MIKASWAY, AI-ASSISTED", "PIXEL ART, CONSOLES, MENUS"];

/// The work Floppy builds on. The Game Boy carts, their bezels and the first wallpaper are still
/// Markus's, from slot.
pub const CREDITS: [&str; 11] = [
    "BUILT ON SLOT BY",
    "BRANDON T. KOWALSKI,",
    "ITS ART BY MARKUS.",
    "EMULATION BY MGBA, GPSP,",
    "GAMBATTE AND MORE.",
    "SYSTEM: BASEOS BY PVAIBHAV.",
    "TYPE: OPEN SANS, NERD FONTS",
    "SYMBOLS BY RYAN L MCINTYRE.",
    "PANEL MASK FROM GIGAHERZ'S",
    "LCD3X. CART SOUNDS FROM",
    "BRANDON'S OWN GAME BOY.",
];

/// Floppy's own small print: under the panel, then under the credits.
pub(crate) const READY: &str = "DRIVE A: READY";
pub(crate) const MADE: [&str; 2] = ["MADE ON AN SD CARD", "INSERT CART TO PLAY"];

pub const ORIGIN: [&str; 2] = ["S/LOT-USA", "MADE IN ITHACA"];

pub const COPYRIGHT: &str = "\u{a9} 2026 BRANDON T. KOWALSKI";

pub const HOME: &str = "MORE CREDITS: SEE README.";

/// The console's name as the sticker prints it, without its maker. None when BaseOS gives no name,
/// or one that is not an Anbernic's.
const MODEL_GLYPHS: &str = include_str!("../assets/model_glyphs.txt");

fn glyphs(name: &str) -> Option<(Vec<(f32, &'static str)>, f32)> {
    let mut x = 0.0;
    let mut glyphs = Vec::new();
    for ch in name.chars() {
        let (advance, path) = MODEL_GLYPHS.lines().find_map(|line| {
            let mut cols = line.split('\t');
            (cols.next()?.chars().eq([ch])).then_some(())?;
            Some((cols.next()?.parse::<f32>().ok()?, cols.next()?))
        })?;
        if !path.is_empty() {
            glyphs.push((x, path));
        }
        x += advance;
    }
    (!glyphs.is_empty()).then_some((glyphs, x))
}

pub(crate) fn model_name(model: &str) -> Option<String> {
    let first = model.split('/').next().unwrap_or_default().trim().to_uppercase();
    let name = first.strip_prefix("ANBERNIC ").unwrap_or(&first).trim();
    (name.starts_with("RG") && glyphs(name).is_some()).then(|| name.to_string())
}

/// What the console says of itself. A value that cannot be read has no row.
pub fn head_rows(f: &StickerFields) -> Vec<String> {
    let number = (model_name(f.model).as_deref() == Some("RG34XX SP"))
        .then(|| "MODEL NO. FLP-34SP".to_string());
    let battery = f.battery.map(|p| format!("BATTERY : LI-ION ({p}%)"));
    let screen = f.screen.map(|(w, h)| format!("SCREEN : {w} X {h}"));
    [number, battery, screen].into_iter().flatten().collect()
}

pub(crate) fn split_check(serial: &str) -> (&str, &str) {
    let at = serial.char_indices().last().map_or(0, |(i, _)| i);
    serial.split_at(at)
}

pub(crate) fn version_lines(f: &StickerFields) -> Vec<String> {
    let mut out = vec![format!("VERSION {}", f.version)];
    let baseos = f.baseos.filter(|v| !v.is_empty());
    out.extend(baseos.map(|v| format!("{} {v}", f.os)));
    out
}

/// The lines under the name, set against the right edge.
fn foot_lines(f: &StickerFields) -> Vec<String> {
    let mut out = vec![format!("SLOT {COPYRIGHT}")];
    out.extend(version_lines(f));
    out.push(HOME.to_string());
    out
}

pub fn sticker_lines(f: &StickerFields) -> Vec<String> {
    let mut out = head_rows(f);
    out.extend(MAKERS.iter().map(|s| s.to_string()));
    out.extend(CREDITS.iter().map(|s| s.to_string()));
    out.extend(MADE.iter().map(|s| s.to_string()));
    let (body, check) = split_check(f.serial);
    out.push(format!("{body} {check}"));
    out.push(READY.to_string());
    out.push(match model_name(f.model) {
        Some(name) => format!("ANBERNIC {name}"),
        None => UNKNOWN.to_string(),
    });
    out.extend(foot_lines(f));
    out
}

pub(crate) struct Canvas {
    pub(crate) px: Vec<u8>,
    w: u32,
    h: u32,
}

impl Canvas {

    pub(crate) fn set(&mut self, x: u32, y: u32, c: [u8; 3], a: u8) {
        if x >= self.w || y >= self.h {
            return;
        }
        let at = ((y * self.w + x) * 4) as usize;
        self.px[at..at + 3].copy_from_slice(&c);
        self.px[at + 3] = a;
    }

    pub(crate) fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, c: [u8; 3]) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                self.set(xx, yy, c, 255);
            }
        }
    }

    pub(crate) fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: [u8; 3]) {
        let (x, y, w, h, t) = (x as u32, y as u32, w as u32, h as u32, t as u32);
        self.rect(x, y, w, t, c);
        self.rect(x, y + h - t, w, t, c);
        self.rect(x, y, t, h, c);
        self.rect(x + w - t, y, t, h, c);
    }

}

impl Canvas {
    pub(crate) fn barcode(&mut self, panel_x: u32, panel_w: u32, bars_y: u32, bars_h: u32, payload: &str) {
        let Some(run) = code39(&format!("*{payload}*")) else {
            return;
        };
        let syms = run.len() as f32 / 9.0;
        let per_sym = 3.0 * CODE39_WIDE + 7.0 * CODE39_NARROW;
        let scale = ((panel_w as f32 - 12.0) / (syms * per_sym + 20.0 * CODE39_NARROW)).min(2.0);
        let total_for = |narrow: u32, wide: u32| -> u32 {
            run.iter()
                .map(|w| if *w { wide } else { narrow })
                .sum::<u32>()
                + (run.len() as u32 / 9) * narrow
        };
        let top = ((CODE39_NARROW * scale).round() as u32).max(1);
        let (narrow, wide, total) = (1..=top)
            .rev()
            .flat_map(|n| {
                let w = ((CODE39_WIDE * n as f32).round() as u32).max(n * 2);
                (n * 2..=w).rev().map(move |w| (n, w))
            })
            .map(|(n, w)| (n, w, total_for(n, w)))
            .find(|&(n, _, t)| t + 20 * n <= panel_w)
            .unwrap_or((1, 2, total_for(1, 2)));
        let mut x = panel_x + panel_w.saturating_sub(total) / 2;
        for chunk in run.chunks_exact(9) {
            for (n, is_wide) in chunk.iter().enumerate() {
                let ew = if *is_wide { wide } else { narrow };
                if n.is_multiple_of(2) {
                    self.rect(x, bars_y, ew, bars_h, BLACK);
                }
                x += ew;
            }
            x += narrow;
        }
    }

}

pub const DS_STICKER_W: u32 = 600;
pub const DS_STICKER_H: u32 = 368;

const DS_MODEL: &str = "RG DS+";

pub const DS_CREDITS: &str = "The exquisite skeuomorphic artwork made by Markus. \
Emulation powered by DSperate, mGBA, gpSP and Gambatte. Type is Open Sans and Nerd \
Fonts Symbols by Ryan L McIntyre. The panel mask is derived from Gigaherz's LCD3x. \
The cart sounds are my childhood Game\u{a0}Boy and my adulthood DS\u{a0}Lite.";

pub const DS_MODEL_NO: &str = "MODEL NO. NTR-002";

pub const DS_SERVICE: &str = "FOR CONSUMER SERVICE: SLOT-CFW.FYI";

pub const DS_BADGE: &str = "SLOT";

pub const DS_SEAL: [&str; 2] = ["RUSS", "APPROVED"];

const DS_GAP: &str = "   ";

pub fn ds_head_rows(f: &StickerFields) -> [String; 3] {
    let battery = match f.battery {
        Some(p) => format!("BATTERY: LI-ION ({p}%)"),
        None => "BATTERY: LI-ION".to_string(),
    };
    let mut version = format!("VERSION {}", f.version);
    if let Some(os) = f.baseos {
        version.push_str(&format!("{DS_GAP}DSOS {os}"));
    }
    [
        COPYRIGHT.to_string(),
        format!("RATING: 5V{DC}1.5A{DS_GAP}{battery}"),
        version,
    ]
}

pub fn ds_sticker_lines(f: &StickerFields) -> Vec<String> {
    let mut out = vec![DS_MODEL_NO.to_string()];
    out.extend(ds_head_rows(f));
    out.push(DS_BADGE.to_string());
    out.push(DS_SEAL.join(" "));
    out.push(DS_CREDITS.to_string());
    out.push(DS_SERVICE.to_string());
    let (body, check) = split_check(f.serial);
    out.push(format!("{body} {check}"));
    out.extend(ORIGIN.iter().rev().map(|s| s.to_string()));
    out
}

impl Canvas {
    pub(crate) fn blank(w: u32, h: u32) -> Canvas {
        Canvas {
            px: vec![0; (w * h * 4) as usize],
            w,
            h,
        }
    }

}

pub(crate) const STICKER_MARGIN: f32 = 16.0;

pub fn sticker_rect(canvas: slot_gfx::Canvas) -> (f32, f32, f32, f32) {
    sticker_rect_sized(canvas, STICKER_W, STICKER_H)
}

pub fn sticker_rect_sized(canvas: slot_gfx::Canvas, w: u32, h: u32) -> (f32, f32, f32, f32) {
    let (w, h) = (w as f32, h as f32);
    let room = canvas.w - 2.0 * STICKER_MARGIN;
    let scale = (room / w).min(1.0);
    let (w, h) = ((w * scale).round(), (h * scale).round());
    (
        canvas.centred(w).round(),
        ((canvas.h - h) / 2.0).round(),
        w,
        h,
    )
}

pub fn draw_sticker(
    canvas: slot_gfx::Canvas,
    face: Option<(TexId, u32, u32)>,
    out: &mut Vec<Draw>,
) {
    let Some((tex, fw, fh)) = face else {
        return;
    };
    let (x, y, w, h) = sticker_rect_sized(canvas, fw, fh);
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha: 1.0,
    });
}
