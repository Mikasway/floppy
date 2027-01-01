//! The regional cartridge the player chose for one game, on the consoles that had several: a NES
//! game in a Famicom cartridge, a European Super Nintendo one in the American shell.
//!
//! In a file of its own. `cart_shell.txt` knows no console, so a choice there would reach the game
//! of the same name on another one; and a version that does not know this file leaves it alone and
//! loses none of its own choices.

use std::collections::HashMap;
use std::path::Path;

use crate::cart_shell::{key, Outline, ShellChoice, ShellFinish};
use crate::{ini, Platform};

pub const CART_FORM_FILE: &str = "Config/cart_form.txt";
/// What a game back on Automatic is written with: a patched one would else take its original's.
const AUTO: &str = "auto";

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum CartForm {
    Nes,
    Famicom,
    SnesUs,
    /// The Super Famicom and PAL cartridge.
    Snes,
    MegaDrive,
    MegaDriveJp,
    MasterSystem,
    MasterSystemJp,
}

impl CartForm {
    /// The forms a console's games can take, in the order they are offered. None for a console
    /// with a single one.
    pub fn of(platform: Platform) -> &'static [CartForm] {
        match platform {
            Platform::Nes => &[CartForm::Nes, CartForm::Famicom],
            Platform::Snes => &[CartForm::SnesUs, CartForm::Snes],
            Platform::Md => &[CartForm::MegaDrive, CartForm::MegaDriveJp],
            Platform::Sms => &[CartForm::MasterSystem, CartForm::MasterSystemJp],
            _ => &[],
        }
    }

    /// The word of the file.
    pub fn name(self) -> &'static str {
        match self {
            CartForm::Nes => "nes",
            CartForm::Famicom => "famicom",
            CartForm::SnesUs => "snes-us",
            CartForm::Snes => "snes",
            CartForm::MegaDrive => "megadrive",
            CartForm::MegaDriveJp => "megadrive-jp",
            CartForm::MasterSystem => "mastersystem",
            CartForm::MasterSystemJp => "mastersystem-jp",
        }
    }
}

/// A game in the file: its console's folder, then its name.
pub fn line_key(platform: Platform, stem: &str) -> String {
    format!("{}/{}", platform.dir_name(), key(stem))
}

/// Every choice the card holds.
#[derive(Default)]
pub struct Forms(HashMap<String, String>);

impl Forms {
    pub fn load(root: &Path) -> Forms {
        let lines = ini::read(root, CART_FORM_FILE);
        Forms(lines.into_iter().map(|(name, form)| (key(&name), form)).collect())
    }

    /// What the card says of a game: nothing, or the form chosen. A word that is none of its
    /// console's, from another version or by hand, is Automatic.
    pub fn get(&self, platform: Platform, stem: &str) -> Option<Option<CartForm>> {
        let word = self.0.get(&line_key(platform, stem))?;
        Some(CartForm::of(platform).iter().copied().find(|f| f.name() == word))
    }
}

pub fn write(root: &Path, platform: Platform, stem: &str, form: Option<CartForm>) -> std::io::Result<()> {
    ini::write(root, CART_FORM_FILE, &line_key(platform, stem), form.map_or(AUTO, CartForm::name))
}

/// The form a cart's shell carries.
pub fn form_of(shell: Option<ShellChoice>) -> Option<CartForm> {
    match shell?.outline {
        Outline::Form { form, .. } => Some(form),
        _ => None,
    }
}

/// `shell` in another form, or back in its console's own way. A colour it was given stays.
pub fn with_form(shell: Option<ShellChoice>, form: Option<CartForm>) -> Option<ShellChoice> {
    let painted = shell.filter(|s| !matches!(s.outline, Outline::Form { painted: false, .. }));
    let Some(form) = form else {
        let was = form_of(shell).is_some();
        return painted.map(|s| ShellChoice { outline: if was { Outline::Auto } else { s.outline }, ..s });
    };
    let plain = ShellChoice { outline: Outline::Auto, colour: [0; 3], finish: ShellFinish::Solid };
    Some(ShellChoice {
        outline: Outline::Form { form, painted: painted.is_some() },
        ..painted.unwrap_or(plain)
    })
}
