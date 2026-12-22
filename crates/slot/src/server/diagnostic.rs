//! `GET /api/diagnostic`: the diagnostic report of this console, as a text file to download.
//! Behind the PIN like the rest of `/api`. It only reads the card, and sends nothing anywhere.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use slot_store::{core_for_platform, read_selected_cores, read_slot_state, Platform};

use super::{Measure, Reply, Request};
use crate::build_info::Build;
use crate::diagnostic::{report, Facts, Logs};
use crate::diagnostic_mask::Mask;

pub const FILE_NAME: &str = "floppy-diagnostic.txt";

/// What is read from the end of each log: the last things that happened are the ones asked for.
const LOG_MAX: u64 = 256 * 1024;
/// A config file bigger than this is not one of ours.
const CONF_MAX: u64 = 256 * 1024;

/// More config files than Floppy ever wrote.
const CONF_FILES: usize = 64;

const MODEL: &str = "/proc/device-tree/model";
const SCREEN_MODES: &str = "/sys/class/graphics/fb0/modes";
const SCREEN_SIZE: &str = "/sys/class/graphics/fb0/virtual_size";
const BASEOS_CONF: &str = "/run/baseos.conf";
const PPSSPP_INI: &str = "Saves/PSP/SYSTEM/ppsspp.ini";
const PPSSPP_PRIVATE: [&str; 3] = ["NickName", "MacAddress", "proAdhocServer"];
const PSP_BROKEN: &str = "System/PPSSPP/broken";

pub fn download(root: &Path, req: &Request, measure: Measure) -> Reply {
    if req.path.len() != 2 {
        return Reply::error(404, "not found");
    }
    if req.method != "GET" && req.method != "HEAD" {
        return Reply::error(405, "method not allowed");
    }
    let connected = super::wifi_ip().is_some();
    let mut mask = mask(root);
    // The code this request came in with: the one the console shows right now.
    if let Some(pin) = super::gate::pin_sent(&req.headers) {
        mask.code(&pin);
    }
    let text = report(&facts(root, measure, connected), &mask);
    Reply::Text(text)
        .with_header(
            "Content-Disposition",
            &format!("attachment; filename=\"{FILE_NAME}\""),
        )
        .with_header("Cache-Control", "no-store")
        .with_header("X-Content-Type-Options", "nosniff")
}

/// Every value the card's config files hold is a secret to the report.
fn mask(root: &Path) -> Mask {
    let mut mask = Mask::new();
    mask.root(root);
    if let Ok(full) = root.canonicalize() {
        mask.root(&full);
    }
    let mut files = 0;
    let mut feed = |path: &Path| {
        if !path.is_file() {
            return;
        }
        files += 1;
        match small(path) {
            Some(text) if files <= CONF_FILES => mask.config(&text),
            // Too big, too many or unreadable: its values cannot be told from the rest.
            _ => mask.distrust(),
        }
    };
    for entry in std::fs::read_dir(root.join("Config"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        let conf = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "conf" | "toml"));
        if conf {
            feed(&path);
        }
    }
    for account in std::fs::read_dir(root.join("Saves/RetroAchievements"))
        .into_iter()
        .flatten()
        .flatten()
    {
        feed(&account.path().join("auth.json"));
    }
    feed(Path::new(BASEOS_CONF));
    // Files of plain settings with a private value or two among them.
    mask.secret(&read_slot_state(root).nickname);
    let ini = root.join(PPSSPP_INI);
    match small(&ini) {
        Some(text) => mask.private_keys(&text, &PPSSPP_PRIVATE),
        None if ini.exists() => mask.distrust(),
        None => {}
    }
    mask
}

fn facts(root: &Path, measure: Measure, wifi_connected: bool) -> Facts {
    let build = Build::current();
    let state = read_slot_state(root);
    let cores = Platform::ALL
        .iter()
        .map(|p| {
            let core = core_for_platform(root, "", *p, state.gb_core);
            (p.name().to_string(), core.text().to_string())
        })
        .collect();
    let space = measure(root);
    let logs = crate::root::logs_dir(root);
    let log = |name: &str| end_of(&logs.join(name));
    let conf = |name: &str| small(&root.join(name)).unwrap_or_default();
    Facts {
        version: build.version.to_string(),
        build: build.serial(),
        date: build.date.to_string(),
        device: crate::baseos::var("BASEOS_MODEL").or_else(|| first_line(Path::new(MODEL))),
        screen: first_line(Path::new(SCREEN_MODES)).or_else(|| first_line(Path::new(SCREEN_SIZE))),
        cores,
        cores_chosen_by_hand: read_selected_cores(root).len(),
        psp_engine_broken: root.join(PSP_BROKEN).exists(),
        space: (space.total > 0).then_some((space.free, space.total)),
        wifi_connected,
        wifi_saved: conf(crate::update::WIFI_CONF).matches("network={").count(),
        services: vec![
            (
                "RomM".to_string(),
                has_key(&conf("Config/romm.conf"), "token"),
            ),
            (
                "RetroAchievements".to_string(),
                slot_achievements::account(root).is_some(),
            ),
            (
                "Synchronisation entre consoles".to_string(),
                has_key(&conf("Config/sync.conf"), "group"),
            ),
        ],
        logs: Logs {
            current: log("slot.log"),
            previous: log("slot.log.1"),
            session: log("slot-session.log"),
            update: log("slot-update.log"),
            external: log("external.log"),
            card: log(crate::card_log::CARD_LOG_NAME),
            crashes: log("crash/cores.log"),
        },
    }
}

fn has_key(conf: &str, key: &str) -> bool {
    conf.lines()
        .filter_map(|line| line.split_once('='))
        .any(|(k, v)| k.trim() == key && !v.trim().is_empty())
}

fn small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > CONF_MAX {
        return None;
    }
    Some(String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned())
}

fn first_line(path: &Path) -> Option<String> {
    let text = small(path)?;
    let line = text.lines().next()?.trim_matches(['\0', ' ']).to_string();
    (!line.is_empty()).then_some(line)
}

/// The last `LOG_MAX` bytes of a log, from the start of a line.
fn end_of(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let skipped = len.saturating_sub(LOG_MAX);
    file.seek(SeekFrom::Start(skipped)).ok()?;
    let mut bytes = Vec::new();
    file.take(LOG_MAX).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(match (skipped > 0, text.find('\n')) {
        (true, Some(at)) => text[at + 1..].to_string(),
        _ => text.into_owned(),
    })
}
