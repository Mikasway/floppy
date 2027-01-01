//! `Logs/slot-sleep.log`: the last lines of [`crate::lid_watch`], written off the display's thread.
//! A card that refuses them breaks nothing: they go with the next ones.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};

use slot_store::atomic_write;

pub const SLEEP_LOG: &str = "slot-sleep.log";

/// Two lines a sleep: some thirty of them, about ten kilobytes.
const KEPT: usize = 60;
/// More than [`KEPT`] lines ever weigh: a file bigger than this is not ours, and starts afresh.
const BYTES_MAX: u64 = 64 * 1024;

#[derive(Default)]
pub struct LidLog {
    writer: Option<Sender<(PathBuf, Vec<String>)>>,
}

impl LidLog {
    pub fn write(&mut self, root: &Path, lines: Vec<String>) {
        let writer = self.writer.get_or_insert_with(|| {
            let (tx, rx) = channel::<(PathBuf, Vec<String>)>();
            // Without a thread, the lines are lost: they are not worth a frame.
            let _ = std::thread::Builder::new()
                .name("slot-lidlog".into())
                .spawn(move || {
                    let mut waiting = Vec::new();
                    for (root, lines) in rx {
                        waiting.extend(lines);
                        if add(&root, &waiting).is_ok() {
                            waiting.clear();
                        }
                        let over = waiting.len().saturating_sub(KEPT);
                        waiting.drain(..over);
                    }
                });
            tx
        });
        let _ = writer.send((root.to_path_buf(), lines));
    }
}

/// Adds the lines to the file, and keeps the last ones only.
pub fn add(root: &Path, lines: &[String]) -> std::io::Result<()> {
    let file = crate::root::logs_dir(root).join(SLEEP_LOG);
    let ours = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= BYTES_MAX);
    let old = match ours {
        true => String::from_utf8_lossy(&std::fs::read(&file)?).into_owned(),
        false => String::new(),
    };
    let all: Vec<&str> = old
        .lines()
        .chain(lines.iter().map(String::as_str))
        .collect();
    let mut text = all[all.len().saturating_sub(KEPT)..].join("\n");
    text.push('\n');
    atomic_write(&file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_keeps_its_last_lines_only() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("Logs")).unwrap();
        for i in 0..KEPT + 5 {
            add(d.path(), &[format!("ligne {i}")]).unwrap();
        }
        let text = std::fs::read_to_string(d.path().join("Logs").join(SLEEP_LOG)).unwrap();
        assert_eq!(text.lines().count(), KEPT);
        assert!(text.starts_with("ligne 5\n") && text.ends_with("ligne 64\n"));
    }

    #[test]
    fn a_card_that_is_out_gets_nothing_made_on_it_and_the_lines_come_later() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("Logs").join(SLEEP_LOG);
        let mut log = LidLog::default();
        let (missing, back) = (d.path().join("out"), d.path());
        std::fs::create_dir(back.join("Logs")).unwrap();
        log.write(&missing, vec!["première".into()]);
        log.write(back, vec!["seconde".into()]);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !file.exists() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "première\nseconde\n");
        assert!(!missing.exists());
    }
}
