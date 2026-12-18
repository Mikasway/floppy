//! The NES / Famicom, Super Nintendo, Mega Drive, Master System and Game Gear moulds: their
//! art, where the label sits on each, and which mould (and which colour) a game's cart came in.
//!
//! Ported from slot. for Android (github.com/Baggio94/slot-for-android, GPL-3.0): the moulds
//! are its `assets/home/*_neutral.png` shells (drawn by Siham from ScreenScraper's support-2D
//! captures), shrunk to their logical size, and the choice of mould and colour is its
//! `home_art::home_pick`, with its Famicom and per-game shell tables (`assets/home/*.tsv`).
//! Like the Game Boy carts, each is a neutral 50% grey shell the game's colour is blended onto.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use slot_store::{Cart, Platform};
use unicode_normalization::UnicodeNormalization;

use crate::art::decode_png_bytes;

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum HomeMould {
    Nes,
    Famicom,
    FamicomNamco,
    FamicomKonami,
    /// The Super Famicom and PAL cart.
    Snes,
    SnesUs,
    MegaDrive,
    MegaDriveJp,
    MegaDriveEa,
    MegaDriveAccolade,
    MegaDriveCodemasters,
    /// Virtua Racing's big cart.
    MegaDriveVr,
    /// Sonic & Knuckles' lock-on cart.
    MegaDriveSk,
    MasterSystem,
    /// The Japanese Master System's (Mark III) taller cart.
    MasterSystemJp,
    GameGear,
    /// Codemasters' taller Game Gear cart.
    GameGearCodemasters,
    NeoGeo,
}

/// Every mould is a Game Boy pak's width; its height follows the real shell.
pub const HOME_CART_W: u32 = 312;

struct MouldArt {
    h: u32,
    /// The label well: x, y, w, h.
    label: (u32, u32, u32, u32),
    /// The row a label shown whole may not reach (see `label_whole`), None for a label that
    /// fills its well.
    floor: Option<u32>,
    /// The plain shell's colour when nothing names another.
    colour: [u8; 3],
    neutral: &'static [u8],
    decal: Option<&'static [u8]>,
}

macro_rules! art {
    ($name:literal, $h:expr, $label:expr, $colour:expr) => {
        MouldArt {
            h: $h,
            label: $label,
            floor: None,
            colour: $colour,
            neutral: include_bytes!(concat!("../assets/home/", $name, ".png")),
            decal: None,
        }
    };
    ($name:literal, $h:expr, $label:expr, $colour:expr, decal) => {
        MouldArt {
            decal: Some(include_bytes!(concat!(
                "../assets/home/",
                $name,
                "_decal.png"
            ))),
            ..art!($name, $h, $label, $colour)
        }
    };
}

// The heights, wells and colours are slot. for Android's (home_art.rs ARTS), but for the US Super
// Nintendo's and Namco's Famicom wells, widened to the recess their art draws, and the Neo Geo's,
// whose recess was drawn 11 px deeper to hold a whole AES label scan.
static ARTS: [MouldArt; 18] = [
    art!("nes", 352, (126, 0, 145, 239), [126, 126, 128]),
    art!("fc", 207, (22, 22, 269, 133), [196, 125, 8]),
    art!("fc_namco", 204, (14, 33, 286, 138), [18, 18, 18]),
    art!("fc_konami", 294, (27, 25, 214, 159), [12, 21, 34]),
    // A Super Nintendo label is shown whole, down to 4 px above the slot (row 128) or the US
    // cart's lower panel (row 116).
    MouldArt {
        floor: Some(124),
        ..art!("snes", 215, (22, 11, 269, 92), [162, 157, 163])
    },
    MouldArt {
        floor: Some(112),
        ..art!("snes_us", 200, (59, 0, 193, 86), [163, 156, 163])
    },
    art!("md", 210, (48, 0, 216, 179), [18, 18, 19]),
    art!("md_jp", 209, (39, 0, 232, 175), [12, 12, 12]),
    art!("md_ea", 290, (62, 0, 218, 240), [14, 14, 15], decal),
    art!("md_accolade", 285, (42, 0, 229, 221), [14, 14, 15]),
    art!("md_codemasters", 246, (52, 0, 214, 211), [14, 14, 15]),
    art!("md_vr", 306, (34, 48, 248, 118), [18, 19, 19]),
    art!("md_sk", 216, (17, 52, 276, 29), [14, 14, 15]),
    art!("sms", 200, (8, 4, 296, 42), [18, 18, 18]),
    art!("sms_jp", 360, (29, 2, 254, 209), [18, 18, 18]),
    art!("gg", 316, (28, 58, 256, 185), [20, 20, 20]),
    art!("gg_codemasters", 367, (41, 17, 231, 295), [20, 20, 20]),
    // The recess's width; as tall as a real AES label scan (600x441) at that width.
    art!("neogeo", 226, (83, 1, 146, 107), [19, 19, 20]),
];

impl HomeMould {
    pub const ALL: [HomeMould; 18] = [
        HomeMould::Nes,
        HomeMould::Famicom,
        HomeMould::FamicomNamco,
        HomeMould::FamicomKonami,
        HomeMould::Snes,
        HomeMould::SnesUs,
        HomeMould::MegaDrive,
        HomeMould::MegaDriveJp,
        HomeMould::MegaDriveEa,
        HomeMould::MegaDriveAccolade,
        HomeMould::MegaDriveCodemasters,
        HomeMould::MegaDriveVr,
        HomeMould::MegaDriveSk,
        HomeMould::MasterSystem,
        HomeMould::MasterSystemJp,
        HomeMould::GameGear,
        HomeMould::GameGearCodemasters,
        HomeMould::NeoGeo,
    ];

    fn art(self) -> &'static MouldArt {
        &ARTS[self as usize]
    }

    /// The face's size: every mould of a console is drawn on the same canvas, the tallest of
    /// them, the shorter ones standing at its foot (so a Famicom cart goes in the slot as a NES
    /// cart does and is drawn at its own proportions).
    pub fn size(self) -> (u32, u32) {
        (HOME_CART_W, box_h(self.platform()))
    }

    /// Transparent rows above the mould on its console's canvas.
    fn pad(self) -> u32 {
        box_h(self.platform()) - self.art().h
    }

    /// The share of the face, from its top, left transparent above a shorter mould.
    pub fn top_share(self) -> f32 {
        self.pad() as f32 / box_h(self.platform()) as f32
    }

    /// The label well as shares of the face: x, y, w, h.
    pub fn label_share(self) -> (f32, f32, f32, f32) {
        let (x, y, w, h) = self.label();
        let (fw, fh) = self.size();
        let (fw, fh) = (fw as f32, fh as f32);
        (x as f32 / fw, y as f32 / fh, w as f32 / fw, h as f32 / fh)
    }

    /// The label well on the face: x, y, w, h.
    pub fn label(self) -> (u32, u32, u32, u32) {
        let (x, y, w, h) = self.art().label;
        (x, y + self.pad(), w, h)
    }

    /// The row on the face a label shown whole may not reach, None for a label that fills its
    /// well (see `label_whole`).
    pub fn floor(self) -> Option<u32> {
        self.art().floor.map(|f| f + self.pad())
    }

    /// Where a label picture at `picture` is pasted on the face (x, y, w, h): the well, or for a
    /// mould with a floor the rectangle `label_whole` gives (None for a label drawn for the well).
    pub fn label_for(self, picture: Option<&Path>) -> (u32, u32, u32, u32) {
        let Some(floor) = self.floor() else {
            return self.label();
        };
        let scan = picture.and_then(crate::label_whole::scan_dims);
        crate::label_whole::place(self.label(), Some(floor), scan).0
    }

    pub fn colour(self) -> [u8; 3] {
        self.art().colour
    }

    pub fn platform(self) -> Platform {
        match self {
            HomeMould::Nes
            | HomeMould::Famicom
            | HomeMould::FamicomNamco
            | HomeMould::FamicomKonami => Platform::Nes,
            HomeMould::Snes | HomeMould::SnesUs => Platform::Snes,
            HomeMould::MegaDrive
            | HomeMould::MegaDriveJp
            | HomeMould::MegaDriveEa
            | HomeMould::MegaDriveAccolade
            | HomeMould::MegaDriveCodemasters
            | HomeMould::MegaDriveVr
            | HomeMould::MegaDriveSk => Platform::Md,
            HomeMould::MasterSystem | HomeMould::MasterSystemJp => Platform::Sms,
            HomeMould::GameGear | HomeMould::GameGearCodemasters => Platform::Gg,
            HomeMould::NeoGeo => Platform::NeoGeo,
        }
    }

    /// The shell a system's carts get when nothing picks another.
    pub fn default_for(platform: Platform) -> Option<HomeMould> {
        match platform {
            Platform::Nes => Some(HomeMould::Nes),
            Platform::Snes => Some(HomeMould::Snes),
            Platform::Md => Some(HomeMould::MegaDrive),
            Platform::Sms => Some(HomeMould::MasterSystem),
            Platform::Gg => Some(HomeMould::GameGear),
            Platform::NeoGeo => Some(HomeMould::NeoGeo),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            HomeMould::Nes => "nes",
            HomeMould::Famicom => "famicom",
            HomeMould::FamicomNamco => "famicom-namco",
            HomeMould::FamicomKonami => "famicom-konami",
            HomeMould::Snes => "snes",
            HomeMould::SnesUs => "snes-us",
            HomeMould::MegaDrive => "megadrive",
            HomeMould::MegaDriveJp => "megadrive-jp",
            HomeMould::MegaDriveEa => "megadrive-ea",
            HomeMould::MegaDriveAccolade => "megadrive-accolade",
            HomeMould::MegaDriveCodemasters => "megadrive-codemasters",
            HomeMould::MegaDriveVr => "megadrive-vr",
            HomeMould::MegaDriveSk => "megadrive-sk",
            HomeMould::MasterSystem => "mastersystem",
            HomeMould::MasterSystemJp => "mastersystem-jp",
            HomeMould::GameGear => "gamegear",
            HomeMould::GameGearCodemasters => "gamegear-codemasters",
            HomeMould::NeoGeo => "neogeo",
        }
    }

    /// The neutral grey shell at its logical size.
    pub fn neutral(self) -> &'static [u8] {
        static CACHE: [OnceLock<Vec<u8>>; 18] = [const { OnceLock::new() }; 18];
        CACHE[self as usize]
            .get_or_init(|| self.padded(decoded(self.art().neutral, self.own_size())))
    }

    /// The outline: the neutral shell's own alpha.
    pub fn mask(self) -> &'static [u8] {
        static CACHE: [OnceLock<Vec<u8>>; 18] = [const { OnceLock::new() }; 18];
        CACHE[self as usize]
            .get_or_init(|| self.neutral().iter().skip(3).step_by(4).copied().collect())
    }

    /// A publisher's decal laid over the coloured shell (EA's).
    pub fn decal(self) -> Option<&'static [u8]> {
        static CACHE: [OnceLock<Option<Vec<u8>>>; 18] = [const { OnceLock::new() }; 18];
        CACHE[self as usize]
            .get_or_init(|| {
                self.art()
                    .decal
                    .map(|png| self.padded(decoded(png, self.own_size())))
            })
            .as_deref()
    }
}

impl HomeMould {
    /// The mould's own size, before it is stood on its console's canvas.
    pub fn own_size(self) -> (u32, u32) {
        (HOME_CART_W, self.art().h)
    }

    fn padded(self, rgba: Vec<u8>) -> Vec<u8> {
        let mut out = vec![0u8; (HOME_CART_W * self.pad() * 4) as usize];
        out.extend_from_slice(&rgba);
        out
    }
}

/// The height of a console's canvas: its tallest mould's.
fn box_h(platform: Platform) -> u32 {
    HomeMould::ALL
        .iter()
        .filter(|m| m.platform() == platform)
        .map(|m| m.art().h)
        .max()
        .unwrap_or(HOME_CART_W)
}

fn decoded(bytes: &[u8], (w, h): (u32, u32)) -> Vec<u8> {
    match decode_png_bytes(bytes) {
        Some((rgba, sw, sh)) if (sw, sh) == (w, h) => rgba,
        // Without its asset the mould is a plain grey block, so the shelf still draws.
        _ => [128u8, 128, 128, 255].repeat((w * h) as usize),
    }
}

/// The Legend of Zelda (and Zelda II) came in gold outside Japan.
const ZELDA_GOLD: [u8; 3] = [158, 133, 54];
const ZELDA_GOLD_KEYS: &[&str] = &[
    "legendofzeldathe",
    "thelegendofzelda",
    "zeldaiitheadventureoflink",
];
const KILLER_INSTINCT: [u8; 3] = [17, 16, 17];
/// Unknown Famicom carts: the most common shell, black.
const FAMICOM_BLACK: [u8; 3] = [16, 16, 16];
/// Super Mario Bros.' own Famicom shell.
const FAMICOM_SMB: [u8; 3] = [196, 125, 8];

const FAMICOM_TSV: &str = include_str!("../assets/home/famicom.tsv");
/// Western titles whose Famicom cart famicom.tsv lists under the Japanese title.
const FAMICOM_ALIAS_TSV: &str = include_str!("../assets/home/famicom_alias.tsv");
/// Carts whose shell is not the console's own colour or mould (Tengen, Color Dreams,
/// Camerica, EA's Mega Drive cart...): system, mould, title key, region (us, eu or any),
/// colour, finish.
const SHELLS_TSV: &str = include_str!("../assets/home/home_shells.tsv");

/// A game's title as the shell tables key it: the name without its tags, lowercased, letters
/// and digits only.
pub fn title_key(name: &str) -> String {
    let mut bare = String::with_capacity(name.len());
    let mut depth = 0u32;
    for ch in name.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => bare.push(ch),
            _ => {}
        }
    }
    bare.nfkd()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn hex(hex: &str) -> Option<[u8; 3]> {
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| [0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0)))
}

fn famicom_table() -> &'static HashMap<&'static str, ([u8; 3], HomeMould)> {
    static TABLE: OnceLock<HashMap<&'static str, ([u8; 3], HomeMould)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        FAMICOM_TSV
            .lines()
            .filter_map(|line| {
                let mut cols = line.split('\t');
                let key = cols.next()?;
                let colour = hex(cols.next()?)?;
                let mould = match cols.next()? {
                    "namco" => HomeMould::FamicomNamco,
                    "konami" => HomeMould::FamicomKonami,
                    _ => HomeMould::Famicom,
                };
                Some((key, (colour, mould)))
            })
            .collect()
    })
}

/// The Famicom cart of a game by its title key, or by the Japanese title its western one
/// stands for.
fn famicom_shell(key: &str) -> Option<([u8; 3], HomeMould)> {
    static ALIAS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let alias = ALIAS.get_or_init(|| {
        FAMICOM_ALIAS_TSV
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once('\t'))
            .collect()
    });
    let table = famicom_table();
    table
        .get(key)
        .or_else(|| table.get(alias.get(key)?))
        .copied()
}

/// A game's own shell on a mould: colour and glitter. Some titles differ by region.
fn own_shell(mould: HomeMould, key: &str, usa: bool) -> Option<([u8; 3], bool)> {
    type Table = HashMap<(&'static str, &'static str, &'static str), ([u8; 3], bool)>;
    static TABLE: OnceLock<Table> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        SHELLS_TSV
            .lines()
            .filter_map(|line| {
                let mut cols = line.split('\t');
                let _system = cols.next()?;
                let mould = cols.next()?;
                let key = cols.next()?;
                let region = cols.next()?;
                let colour = hex(cols.next()?)?;
                let glitter = cols.next()? == "glitter";
                Some(((mould, key, region), (colour, glitter)))
            })
            .collect()
    });
    let region = if usa { "us" } else { "eu" };
    table
        .get(&(mould.name(), key, region))
        .or_else(|| table.get(&(mould.name(), key, "any")))
        .copied()
}

/// Which regions a No-Intro / GoodTools name lists: (Japan, USA, Europe), None when it lists
/// none.
fn name_regions(stem: &str) -> Option<(bool, bool, bool)> {
    let mut found = None::<(bool, bool, bool)>;
    for tag in slot_store::label_tags(stem) {
        for word in tag.split(',') {
            let r = found.get_or_insert((false, false, false));
            match word.trim().to_ascii_lowercase().as_str() {
                "japan" | "j" | "jp" | "jpn" | "asia" | "korea" | "k" => r.0 = true,
                "usa" | "u" | "us" | "canada" | "world" | "w" | "brazil" | "b" => r.1 = true,
                "europe" | "e" | "eu" | "pal" | "france" | "germany" | "spain" | "italy" | "uk"
                | "australia" | "sweden" | "netherlands" | "f" | "g" | "scandinavia" => r.2 = true,
                _ => {}
            }
        }
    }
    found.filter(|r| r.0 || r.1 || r.2)
}

/// The automatic shell of a home console cart, as the real one: the region's mould (Famicom,
/// the US Super Nintendo, the Japanese Mega Drive...), a publisher's own (Namco and Konami
/// Famicom carts, EA, Accolade and Codemasters on the Mega Drive) and the game's colour where it
/// is known. The bool is a glitter finish.
pub fn home_pick(platform: Platform, stem: &str) -> Option<(HomeMould, [u8; 3], bool)> {
    pick(platform, stem, None)
}

/// `home_pick` for a game with its real label: a Super Nintendo, NES or Mega Drive cart takes
/// the mould its scan was cut for, whatever its name says (a US scan on a European game gets the
/// US cart, a Famicom scan on a US game the Famicom), so the label lands in a well of its own
/// shape.
pub fn home_pick_labelled(
    platform: Platform,
    stem: &str,
    label: Option<&Path>,
) -> Option<(HomeMould, [u8; 3], bool)> {
    let of_scan: fn((u32, u32)) -> Option<HomeMould> = match platform {
        Platform::Snes => snes_mould_of_scan,
        Platform::Nes => nes_mould_of_scan,
        Platform::Md => md_mould_of_scan,
        _ => return pick(platform, stem, None),
    };
    let scanned = label
        .and_then(crate::label_shape::label_dims)
        .and_then(of_scan);
    pick(platform, stem, scanned)
}

/// The Super Nintendo mould a label's shape was scanned from: a US label (600x257, 2.33) is
/// squarer than a Super Famicom or PAL one (600x209, 2.87; cut from a PAL cart photo, up to
/// about 3.9). None for a picture of neither shape (a box cover), which the name then decides.
fn snes_mould_of_scan((w, h): (u32, u32)) -> Option<HomeMould> {
    let ratio = w as f32 / h as f32;
    match ratio {
        r if (2.0..2.6).contains(&r) => Some(HomeMould::SnesUs),
        r if (2.6..4.5).contains(&r) => Some(HomeMould::Snes),
        _ => None,
    }
}

/// The NES family a label's shape was scanned from: a NES label stands tall (365x600, 0.61), a
/// Famicom one lies wide (600x288, 2.08). Between them (a box cover, about 0.7; a whole cart's
/// photo, about 0.9) the name decides. The Famicom answer is the family: a Namco or Konami game
/// keeps its own cart.
fn nes_mould_of_scan((w, h): (u32, u32)) -> Option<HomeMould> {
    let ratio = w as f32 / h as f32;
    match ratio {
        r if (0.5..0.68).contains(&r) => Some(HomeMould::Nes),
        r if (1.5..4.0).contains(&r) => Some(HomeMould::Famicom),
        _ => None,
    }
}

/// The Mega Drive a label's shape was scanned from: a Japanese label (600x450, 1.33) is wider
/// than a Genesis or European one (600x500, 1.20; cut by hand up to about 1.30). Outside both
/// (a box, a cart's photo) the name decides. The western answer leaves a publisher's own cart
/// (EA, Accolade...) to a western name; a Japanese one gets the plain western cart.
fn md_mould_of_scan((w, h): (u32, u32)) -> Option<HomeMould> {
    let ratio = w as f32 / h as f32;
    match ratio {
        r if (1.15..1.30).contains(&r) => Some(HomeMould::MegaDrive),
        r if (1.30..1.36).contains(&r) => Some(HomeMould::MegaDriveJp),
        _ => None,
    }
}

fn pick(
    platform: Platform,
    stem: &str,
    scan: Option<HomeMould>,
) -> Option<(HomeMould, [u8; 3], bool)> {
    let (japan_only, usa) = match name_regions(stem) {
        Some((j, u, e)) => (j && !u && !e, u),
        None => (false, false),
    };
    // The scan's own region, where its shape tells one: the Famicom or the Japanese Mega Drive.
    let japan_cart = match scan {
        Some(HomeMould::Famicom | HomeMould::MegaDriveJp) => true,
        Some(HomeMould::Nes | HomeMould::MegaDrive) => false,
        _ => japan_only,
    };
    let key = title_key(stem);
    let own = |mould: HomeMould| {
        let (colour, glitter) = own_shell(mould, &key, usa).unwrap_or((mould.colour(), false));
        (mould, colour, glitter)
    };
    Some(match platform {
        Platform::Nes if japan_cart => {
            let (colour, mould) = famicom_shell(&key).unwrap_or(match key == "supermariobros" {
                true => (FAMICOM_SMB, HomeMould::Famicom),
                false => (FAMICOM_BLACK, HomeMould::Famicom),
            });
            (mould, colour, false)
        }
        Platform::Nes if ZELDA_GOLD_KEYS.contains(&key.as_str()) => {
            (HomeMould::Nes, ZELDA_GOLD, true)
        }
        Platform::Nes => own(HomeMould::Nes),
        Platform::Snes => {
            let mould = scan.unwrap_or(if usa {
                HomeMould::SnesUs
            } else {
                HomeMould::Snes
            });
            match key == "killerinstinct" {
                true => (mould, KILLER_INSTINCT, false),
                false => own(mould),
            }
        }
        Platform::Md => own(if japan_cart {
            HomeMould::MegaDriveJp
        } else if japan_only {
            HomeMould::MegaDrive
        } else {
            [
                HomeMould::MegaDriveEa,
                HomeMould::MegaDriveAccolade,
                HomeMould::MegaDriveCodemasters,
                HomeMould::MegaDriveVr,
                HomeMould::MegaDriveSk,
            ]
            .into_iter()
            .find(|m| own_shell(*m, &key, usa).is_some())
            .unwrap_or(HomeMould::MegaDrive)
        }),
        Platform::Sms => own(
            if japan_only || own_shell(HomeMould::MasterSystemJp, &key, usa).is_some() {
                HomeMould::MasterSystemJp
            } else {
                HomeMould::MasterSystem
            },
        ),
        Platform::NeoGeo => own(HomeMould::NeoGeo),
        Platform::Gg => own(
            match own_shell(HomeMould::GameGearCodemasters, &key, usa).is_some() {
                true => HomeMould::GameGearCodemasters,
                false => HomeMould::GameGear,
            },
        ),
        _ => return None,
    })
}

/// The mould a home console cart is drawn with.
pub fn home_mould_of(cart: &Cart) -> Option<HomeMould> {
    home_pick_labelled(cart.platform, &cart.stem, cart.label.as_deref()).map(|(m, _, _)| m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mould(platform: Platform, stem: &str) -> HomeMould {
        home_pick(platform, stem).unwrap().0
    }

    #[test]
    fn every_famicom_alias_leads_to_a_listed_cart() {
        let table = famicom_table();
        for (western, japanese) in FAMICOM_ALIAS_TSV
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once('\t'))
        {
            assert!(
                table.contains_key(japanese),
                "{japanese} is not in famicom.tsv"
            );
            assert!(
                !table.contains_key(western),
                "{western} is in famicom.tsv already"
            );
        }
    }

    #[test]
    fn western_titles_find_their_japanese_famicom_cart() {
        // Western titles of Famicom carts listed by their Japanese title, chosen by hand.
        for (stem, japanese) in [
            ("Legend of Zelda, The (USA)", "zeldanodensetsu1thehyrulefantasy"),
            ("Mega Man (USA)", "rockman"),
            ("Mega Man 2 (USA)", "rockman2"),
            ("Mega Man 3 (USA)", "rockman3drwilynosaigo"),
            ("Mega Man 4 (USA)", "rockman4aratanaruyabou"),
            ("Mega Man 5 (USA)", "rockman5bluesnowana"),
            ("Mega Man 6 (USA)", "rockman6shijousaidainotatakai"),
            ("Castlevania (USA)", "akumajoudracula"),
            ("Castlevania III - Dracula's Curse (USA)", "akumajoudensetsu"),
            ("Super Mario Bros. 2 (USA)", "supermariousa"),
        ] {
            assert_eq!(
                famicom_shell(&title_key(stem)),
                Some(famicom_table()[japanese]),
                "{stem}"
            );
        }
    }

    #[test]
    fn every_mould_decodes_at_its_size_with_its_well_inside() {
        for m in HomeMould::ALL {
            let rgba = decode_png_bytes(m.art().neutral).expect("the mould decodes");
            assert_eq!((rgba.1, rgba.2), m.own_size(), "{m:?}");
            let (w, h) = m.size();
            let (x, y, lw, lh) = m.label();
            assert!(x + lw <= w && y + lh <= h, "{m:?}'s well is inside it");
            assert_eq!(m.mask().len(), (w * h) as usize);
            assert_eq!(m.neutral().len(), (w * h * 4) as usize);
            assert_eq!(
                m.size(),
                HomeMould::default_for(m.platform()).unwrap().size()
            );
            assert_eq!(
                HomeMould::default_for(m.platform()).unwrap().platform(),
                m.platform()
            );
        }
        assert!(HomeMould::MegaDriveEa.decal().is_some());
    }

    /// The recess each mould's art draws for its label (x0, y0, x1, y1, end exclusive), measured
    /// on the PNGs: the label covers it to the inside of its edge, bevel included, or the grey
    /// bevel shows on both sides of the sticker.
    #[test]
    fn every_well_fills_its_drawn_recess() {
        let recesses = [
            (HomeMould::Nes, (126, 0, 269, 239)),
            (HomeMould::Famicom, (22, 22, 290, 155)),
            (HomeMould::FamicomNamco, (14, 33, 300, 170)),
            (HomeMould::FamicomKonami, (27, 25, 241, 184)),
            (HomeMould::Snes, (22, 11, 291, 103)),
            (HomeMould::SnesUs, (59, 0, 252, 86)),
            (HomeMould::MegaDrive, (48, 0, 265, 179)),
            (HomeMould::MegaDriveJp, (39, 0, 271, 175)),
            (HomeMould::NeoGeo, (83, 1, 229, 108)),
        ];
        for (m, (x0, y0, x1, y1)) in recesses {
            let (x, y, w, h): (u32, u32, u32, u32) = m.art().label;
            let well = (x, y, x + w, y + h);
            let off = [
                well.0.abs_diff(x0),
                well.1.abs_diff(y0),
                well.2.abs_diff(x1),
                well.3.abs_diff(y1),
            ];
            assert!(
                off.iter().all(|d| *d <= 2),
                "{m:?}: well {well:?}, drawn recess {:?}",
                (x0, y0, x1, y1)
            );
        }
    }

    #[test]
    fn regions_pick_the_real_shells() {
        assert_eq!(mould(Platform::Nes, "Gradius (USA)"), HomeMould::Nes);
        assert_eq!(mould(Platform::Nes, "Gradius (Japan)"), HomeMould::Famicom);
        assert_eq!(
            mould(Platform::Nes, "Esper Dream 2 - Aratanaru Tatakai (Japan)"),
            HomeMould::FamicomKonami
        );
        assert_eq!(
            mould(Platform::Nes, "Babel no Tou (Japan)"),
            HomeMould::FamicomNamco
        );
        assert_eq!(
            mould(Platform::Snes, "Super Mario World (USA)"),
            HomeMould::SnesUs
        );
        assert_eq!(
            mould(Platform::Snes, "Super Mario World (Europe)"),
            HomeMould::Snes
        );
        assert_eq!(
            mould(Platform::Snes, "Super Mario World (Japan)"),
            HomeMould::Snes
        );
        assert_eq!(
            mould(Platform::Md, "Sonic the Hedgehog (USA, Europe)"),
            HomeMould::MegaDrive
        );
        assert_eq!(
            mould(Platform::Md, "Sonic the Hedgehog (Japan)"),
            HomeMould::MegaDriveJp
        );
        assert_eq!(
            mould(Platform::Sms, "Alex Kidd in Miracle World (USA, Europe)"),
            HomeMould::MasterSystem
        );
        assert_eq!(
            mould(Platform::Gg, "Sonic the Hedgehog (World)"),
            HomeMould::GameGear
        );
        assert!(home_pick(Platform::Gba, "Metroid Fusion (USA)").is_none());
    }

    #[test]
    fn zelda_is_gold_and_glitters() {
        let (m, colour, glitter) = home_pick(Platform::Nes, "Legend of Zelda, The (USA)").unwrap();
        assert_eq!((m, colour, glitter), (HomeMould::Nes, ZELDA_GOLD, true));
    }

    #[test]
    fn title_keys_drop_tags_and_punctuation() {
        assert_eq!(
            title_key("Legend of Zelda, The (USA) [!]"),
            "legendofzeldathe"
        );
        assert_eq!(title_key("Pokémon"), "pokemon");
    }
}
