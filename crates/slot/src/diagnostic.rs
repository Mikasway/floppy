//! The diagnostic report: one text file that says what runs here and what went wrong last, to
//! send when something does not work. It reads nothing itself: it is given facts and the text of
//! the logs, and everything it writes goes through the mask.

use crate::diagnostic_mask::{Mask, MASKED};

/// Longer log lines are cut: a report is read by a person.
const LINE_MAX: usize = 240;
/// What the mask is given of one line: a longer one is nothing a person wrote.
const MASK_MAX: usize = 4096;
const ERRORS_NOW: usize = 30;
const ERRORS_BEFORE: usize = 15;
const UPDATE_LINES: usize = 8;
const LAUNCH_LINES: usize = 8;
const TAIL_LINES: usize = 12;
const SLEEP_LINES: usize = 20;
const POWER_OFF_LINES: usize = 6;

const LOADING: &str = "emu: loading ";
const READY: &str = "emu: ready";

/// What a line says when something went wrong, in the words the logs use.
const WRONG: [&str; 27] = [
    "error",
    "fail",
    "could not",
    "cannot",
    "can't",
    "refused",
    "panic",
    "crash",
    "sigsegv",
    "sigabrt",
    "sigbus",
    "denied",
    "no such",
    "unreadable",
    "timed out",
    "timeout",
    "watchdog",
    "not answering",
    "would not",
    "corrupt",
    "read-only",
    "invalid",
    "missing",
    "not found",
    "unable",
    "abort",
    "rejected",
];

#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub version: String,
    pub build: String,
    pub date: String,
    pub device: Option<String>,
    pub screen: Option<String>,
    /// A console and the core its games run on when none was chosen for one of them.
    pub cores: Vec<(String, String)>,
    pub cores_chosen_by_hand: usize,
    /// The standalone PSP engine gave up on this console.
    pub psp_engine_broken: bool,
    /// Free and total bytes of the card.
    pub space: Option<(u64, u64)>,
    pub wifi_connected: bool,
    pub wifi_saved: usize,
    /// A service and whether it is set up. Never its address nor its account.
    pub services: Vec<(String, bool)>,
    pub logs: Logs,
}

/// The text of each log, `None` when the card has no such file.
#[derive(Clone, Debug, Default)]
pub struct Logs {
    pub current: Option<String>,
    pub previous: Option<String>,
    pub session: Option<String>,
    pub update: Option<String>,
    pub external: Option<String>,
    pub card: Option<String>,
    pub crashes: Option<String>,
    /// What sleep and waking did, step by step.
    pub sleep: Option<String>,
    /// The last steps of a power off, which nothing else can tell once slot is gone.
    pub power_off: Option<String>,
}

pub fn report(facts: &Facts, mask: &Mask) -> String {
    let mut out = String::new();
    let title = |out: &mut String, text: &str| {
        out.push('\n');
        out.push_str(text);
        out.push('\n');
    };
    let line = |out: &mut String, text: &str| {
        out.push_str("  ");
        out.push_str(text.trim_end());
        out.push('\n');
    };
    // Lines of a log: the only text here that the program did not write itself.
    let lines = |out: &mut String, found: &[&str], none: &str| match found.is_empty() {
        true => line(out, none),
        false => found.iter().for_each(|l| line(out, &shown(mask, l))),
    };

    out.push_str("RAPPORT DE DIAGNOSTIC FLOPPY\n");
    out.push_str("Mots de passe, noms de réseau, adresses et comptes sont remplacés par ");
    out.push_str(MASKED);
    out.push_str(".\nLe rapport cite des noms de jeux. Relis-le avant de l'envoyer.\n");

    if mask.shows_nothing() {
        out.push_str(
            "Journaux masqués en entier : un fichier de configuration de la carte est trop gros,\n",
        );
        out.push_str("illisible ou trop rempli pour dire ce qui est privé.\n");
    }

    title(&mut out, "VERSION");
    line(
        &mut out,
        &format!("Floppy {} ({}, {})", facts.version, facts.build, facts.date),
    );

    title(&mut out, "APPAREIL");
    let read = |value: &Option<String>| match value {
        Some(value) => shown(mask, value),
        None => "inconnu".to_string(),
    };
    line(&mut out, &format!("modèle : {}", read(&facts.device)));
    line(&mut out, &format!("écran : {}", read(&facts.screen)));

    title(&mut out, "MOTEURS");
    for (console, core) in &facts.cores {
        line(&mut out, &format!("{console} : {core}"));
    }
    line(
        &mut out,
        &format!(
            "jeux avec un moteur choisi à la main : {}",
            facts.cores_chosen_by_hand
        ),
    );
    if facts.psp_engine_broken {
        line(
            &mut out,
            "PPSSPP autonome : en panne ici, les jeux PSP tournent sur le moteur intégré",
        );
    }

    title(&mut out, "CARTE");
    match facts.space {
        Some((free, total)) if total > 0 => line(
            &mut out,
            &format!("libre : {} sur {}", size(free), size(total)),
        ),
        _ => line(&mut out, "place libre : inconnue"),
    }

    title(&mut out, "WI-FI");
    line(
        &mut out,
        match facts.wifi_connected {
            true => "état : connecté",
            false => "état : non connecté",
        },
    );
    line(
        &mut out,
        &format!("réseaux enregistrés : {}", facts.wifi_saved),
    );

    title(&mut out, "SERVICES");
    for (service, set_up) in &facts.services {
        let state = match set_up {
            true => "configuré",
            false => "non configuré",
        };
        line(&mut out, &format!("{service} : {state}"));
    }

    let logs = &facts.logs;
    let current = logs.current.as_deref().unwrap_or_default();
    let previous = logs.previous.as_deref().unwrap_or_default();
    let session = logs.session.as_deref().unwrap_or_default();

    title(&mut out, "DERNIER LANCEMENT DE JEU RATÉ");
    let failed = failed_launch(current).or_else(|| failed_launch(previous));
    lines(
        &mut out,
        &failed.unwrap_or_default(),
        "aucun dans les journaux",
    );
    let external = last(&with(session, &["external"]), 4);
    if !external.is_empty() {
        line(&mut out, "moteur externe, dernières lignes du lanceur :");
        lines(&mut out, &external, "");
    }
    if let Some(text) = &logs.external {
        line(&mut out, "moteur externe, fin de son journal :");
        lines(&mut out, &tail(text, TAIL_LINES), "(vide)");
    }

    title(&mut out, "DERNIÈRE MISE À JOUR");
    let mut update = last(&with(session, &["update"]), UPDATE_LINES);
    update.extend(last(&with(previous, &["update"]), UPDATE_LINES));
    update.extend(last(&with(current, &["update"]), UPDATE_LINES));
    lines(&mut out, &update, "aucune trace dans les journaux");
    if let Some(text) = &logs.update {
        line(
            &mut out,
            "journal gardé à la mise à jour, lignes d'erreur :",
        );
        lines(&mut out, &last(&with(text, &WRONG), UPDATE_LINES), "aucune");
    }

    title(&mut out, "DERNIÈRES ERREURS");
    line(&mut out, "lancement en cours :");
    lines(
        &mut out,
        &last(&with(current, &WRONG), ERRORS_NOW),
        "aucune",
    );
    line(&mut out, "lancement précédent :");
    lines(
        &mut out,
        &last(&with(previous, &WRONG), ERRORS_BEFORE),
        "aucune",
    );

    title(&mut out, "CARTE ET PLANTAGES");
    let card = logs.card.as_deref().unwrap_or_default();
    lines(&mut out, &tail(card, TAIL_LINES), "aucune alarme de carte");
    let crashes = logs.crashes.as_deref().unwrap_or_default();
    lines(&mut out, &tail(crashes, 5), "aucun plantage noté");

    title(&mut out, "VEILLE ET EXTINCTION");
    let sleep = logs.sleep.as_deref().unwrap_or_default();
    lines(&mut out, &tail(sleep, SLEEP_LINES), "aucune veille notée");
    if let Some(text) = &logs.power_off {
        line(&mut out, "dernières étapes d'un arrêt :");
        lines(&mut out, &tail(text, POWER_OFF_LINES), "(vide)");
    }

    title(&mut out, "JOURNAUX LUS");
    for (name, text) in [
        ("slot.log", &logs.current),
        ("slot.log.1", &logs.previous),
        ("slot-session.log", &logs.session),
        ("slot-update.log", &logs.update),
        ("external.log", &logs.external),
        ("slot-card.log", &logs.card),
        ("crash/cores.log", &logs.crashes),
        (crate::lid_log::SLEEP_LOG, &logs.sleep),
        ("ags-shutdown-trace.log", &logs.power_off),
    ] {
        match text {
            Some(text) => line(
                &mut out,
                &format!("{} lignes lues dans {name}", text.lines().count()),
            ),
            None => line(&mut out, &format!("absent, {name}")),
        }
    }

    out
}

/// A line from outside, masked then cut: half a secret left at the end of a line would not be
/// recognised. The report's own words never go through the mask, where a hole in a sentence
/// everybody knows would name what it hides.
fn shown(mask: &Mask, text: &str) -> String {
    let text = text.trim_end();
    let (kept, whole) = match text.char_indices().nth(MASK_MAX) {
        Some((at, _)) => (&text[..at], false),
        None => (text, true),
    };
    let masked = mask.apply(&kept.replace('\n', " "));
    // Cut before the mask saw its end: what is left there may be half a secret.
    if !whole {
        return MASKED.to_string();
    }
    cut(&masked)
}

/// The last game that started loading and never got ready, with what the log said next.
pub fn failed_launch(log: &str) -> Option<Vec<&str>> {
    let mut failed = None;
    let mut loading: Option<Vec<&str>> = None;
    for line in log.lines() {
        if line.contains(LOADING) {
            if let Some(block) = loading.take() {
                failed = Some(block);
            }
            loading = Some(vec![line]);
        } else if line.contains(READY) {
            loading = None;
        } else if let Some(block) = &mut loading {
            if block.len() < LAUNCH_LINES {
                block.push(line);
            }
        }
    }
    loading.or(failed)
}

fn with<'a>(log: &'a str, words: &[&str]) -> Vec<&'a str> {
    log.lines()
        .filter(|line| {
            let low = line.to_lowercase();
            words.iter().any(|w| low.contains(w))
        })
        .collect()
}

fn last<'a>(lines: &[&'a str], n: usize) -> Vec<&'a str> {
    lines[lines.len().saturating_sub(n)..].to_vec()
}

fn tail(log: &str, n: usize) -> Vec<&str> {
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    last(&lines, n)
}

fn cut(line: &str) -> String {
    match line.char_indices().nth(LINE_MAX) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_string(),
    }
}

/// `12,3 Go`, `512 Mo`.
pub fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * MB;
    match bytes >= GB {
        true => {
            let tenths = bytes / (GB / 10);
            format!("{},{} Go", tenths / 10, tenths % 10)
        }
        false => format!("{} Mo", bytes / MB),
    }
}
