use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;

pub const CART_SHELL_FILE: &str = "Config/cart_shell.txt";
pub const LABELS_SHELL_FILE: &str = "Labels/cart_shell.txt";
const GLOSS_MARK: &str = "; gloss ";

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Outline {
    Auto,
    Notched,
    Rounded,
    /// The regional cartridge chosen for a console's game, kept in a file of its own
    /// ([`crate::cart_form`]). `painted` when the shell has a colour of its own too.
    Form { form: crate::CartForm, painted: bool },
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ShellFinish {
    Solid,
    Clear,
    Glitter,
    Gloss,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct ShellChoice {
    pub outline: Outline,
    pub colour: [u8; 3],
    pub finish: ShellFinish,
}

impl ShellChoice {
    pub fn parse(value: &str) -> Option<ShellChoice> {
        let mut words = value.split_whitespace();
        let outline = match words.next()? {
            "auto" => Outline::Auto,
            "notched" => Outline::Notched,
            "rounded" => Outline::Rounded,
            _ => return None,
        };
        let hex = words.next()?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let colour = [0, 2, 4].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0));
        let finish = match words.next()? {
            "solid" => ShellFinish::Solid,
            "clear" => ShellFinish::Clear,
            "glitter" => ShellFinish::Glitter,
            "gloss" => ShellFinish::Gloss,
            _ => return None,
        };
        words.next().is_none().then_some(ShellChoice {
            outline,
            colour,
            finish,
        })
    }

    pub fn to_value(&self) -> String {
        let outline = match self.outline {
            Outline::Auto => "auto",
            Outline::Notched => "notched",
            Outline::Rounded => "rounded",
            Outline::Form { form, painted: false } => return form.name().to_string(),
            Outline::Form { form, .. } => form.name(),
        };
        let finish = match self.finish {
            ShellFinish::Solid => "solid",
            ShellFinish::Clear => "clear",
            ShellFinish::Glitter => "glitter",
            ShellFinish::Gloss => "gloss",
        };
        let [r, g, b] = self.colour;
        format!("{outline} {r:02x}{g:02x}{b:02x} {finish}")
    }
}

pub fn key(stem: &str) -> String {
    stem.nfc().collect()
}

fn gloss_marks(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| line.trim_start().strip_prefix(GLOSS_MARK))
}

pub fn choices(text: &str) -> HashMap<String, ShellChoice> {
    let mut out: HashMap<_, _> = crate::ini::parse(text)
        .into_iter()
        .filter_map(|(stem, value)| Some((key(&stem), ShellChoice::parse(&value)?)))
        .collect();
    for line in gloss_marks(text) {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let matching = ShellChoice::parse(value.trim());
        if let Some(choice) = out.get_mut(&key(name.trim())) {
            if choice.finish == ShellFinish::Solid && Some(*choice) == matching {
                choice.finish = ShellFinish::Gloss;
            }
        }
    }
    out
}

pub fn layered(system: &str, labels: &str) -> HashMap<String, ShellChoice> {
    let mut out = choices(system);
    for (stem, value) in crate::ini::parse(labels) {
        if value.trim() == "auto" {
            out.remove(&key(&stem));
        }
    }
    out.extend(choices(labels));
    out
}

/// Every choice the card holds, by [`key`].
pub fn load(root: &std::path::Path) -> HashMap<String, ShellChoice> {
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap_or_default();
    layered(&read(CART_SHELL_FILE), &read(LABELS_SHELL_FILE))
}

pub fn write_choice(
    root: &std::path::Path,
    stem: &str,
    choice: Option<&ShellChoice>,
) -> std::io::Result<()> {
    let path = root.join(LABELS_SHELL_FILE);
    let mut text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let want = key(stem);
    let others: Vec<String> = crate::ini::parse(&text)
        .into_keys()
        .filter(|k| key(k) == want && *k != want)
        .collect();
    for raw in others {
        text = crate::ini::set(&text, &raw, None)?;
    }
    let system = std::fs::read_to_string(root.join(CART_SHELL_FILE)).unwrap_or_default();
    let value = match choice {
        // A previous release still reads the colour and shape. It leaves the comment alone.
        Some(c) if c.finish == ShellFinish::Gloss => Some(ShellChoice {
            finish: ShellFinish::Solid,
            ..*c
        }.to_value()),
        Some(c) => Some(c.to_value()),
        None => choices(&system)
            .contains_key(&want)
            .then(|| "auto".to_string()),
    };
    let mut out: String = crate::ini::set(&text, &want, value.as_deref())?
        .lines()
        .filter(|line| line.trim_start().strip_prefix(GLOSS_MARK)
            .and_then(|line| line.split_once('='))
            .is_none_or(|(stem, _)| key(stem.trim()) != want))
        .flat_map(|line| [line, "\n"])
        .collect();
    if let Some(value) = value.filter(|_| choice.is_some_and(|c| c.finish == ShellFinish::Gloss)) {
        out.push_str(&format!("{GLOSS_MARK}{want} = {value}\n"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::atomic::atomic_write(&path, out.as_bytes())
}
