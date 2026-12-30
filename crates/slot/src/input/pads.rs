//! Follows the gamepad plugged into the console, on a thread of its own: found within a second,
//! read until it is pulled out, found again when it comes back. One at a time, the first.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use slot_retro::ButtonMask;

use super::evdev::{decode, device_name, Keymap, ABS_X, ABS_Y, EVENT_BYTES};
use super::gamepad::{external, is_gamepad, is_xpad, Gamepad, ABS_RZ, ABS_Z};
use super::sticks::range_of;

const RESCAN: Duration = Duration::from_secs(1);

const HERE: u32 = 1 << 16;

/// A pad with a bad cable comes and goes all day: it is not written down each time.
const SAID_MAX: u32 = 20;

/// What the plugged pad holds down, 0 with none.
#[derive(Default)]
struct Held(AtomicU32);

impl Held {
    fn set(&self, pad: Option<ButtonMask>) {
        self.0.store(pad.map_or(0, |mask| HERE | u32::from(mask.0)), Ordering::Relaxed);
    }

    fn get(&self) -> Option<ButtonMask> {
        let packed = self.0.load(Ordering::Relaxed);
        (packed & HERE != 0).then_some(ButtonMask(packed as u16))
    }
}

pub struct Pads(Arc<Held>);

impl Pads {
    pub fn open(keymap: Keymap) -> Pads {
        Pads::open_in(keymap, Path::new(super::device::DEV), Path::new(super::device::SYS))
    }

    pub fn open_in(keymap: Keymap, dev: &Path, sys: &Path) -> Pads {
        let held = Arc::new(Held::default());
        let (dev, sys) = (dev.to_path_buf(), sys.to_path_buf());
        let out = Arc::downgrade(&held);
        let spawned = std::thread::Builder::new().name("slot-pads".into()).spawn(move || {
            let mut said = 0;
            while let Some(out) = out.upgrade() {
                if let Some(node) = find(keymap, &dev, &sys) {
                    follow(&sys, &node, &out, &mut said);
                }
                drop(out);
                std::thread::sleep(RESCAN);
            }
        });
        if let Err(e) = spawned {
            eprintln!("slot: pads: {e}");
        }
        Pads(held)
    }

    /// The buttons held on the plugged pad, `None` with no pad.
    pub fn get(&self) -> Option<ButtonMask> {
        self.0.get()
    }
}

/// The first gamepad that is not the console's own.
pub fn find(keymap: Keymap, dev: &Path, sys: &Path) -> Option<PathBuf> {
    let number = |node: &PathBuf| -> Option<u32> {
        node.file_name()?.to_str()?.strip_prefix("event")?.parse().ok()
    };
    let mut nodes: Vec<(u32, PathBuf)> = std::fs::read_dir(dev)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter_map(|node| Some((number(&node)?, node)))
        .filter(|(_, node)| {
            node.file_name().is_some_and(|name| {
                let device = sys.join(name).join("device");
                external(&device) && is_gamepad(&device)
            })
        })
        .collect();
    if nodes.is_empty() {
        return None;
    }
    let own = keymap.pick_devices(dev, sys);
    nodes.retain(|(_, node)| !own.contains(node));
    nodes.into_iter().min().map(|(_, node)| node)
}

fn follow(sys: &Path, node: &Path, out: &Held, said: &mut u32) {
    let speaks = *said < SAID_MAX;
    *said = said.saturating_add(1);
    let file = match File::open(node) {
        Ok(file) => file,
        Err(e) => {
            if speaks {
                eprintln!("slot: pad {}: {e}", node.display());
            }
            return;
        }
    };
    if speaks {
        eprintln!("slot: pad {} ({})", node.display(), plain(&device_name(sys, node)));
    }
    let xpad = node
        .file_name()
        .is_some_and(|name| is_xpad(&sys.join(name).join("device")));
    let ranges = [ABS_X, ABS_Y, ABS_Z, ABS_RZ]
        .into_iter()
        .filter_map(|code| Some((code, range_of(&file, code)?)))
        .collect();
    read(file, Gamepad::new(xpad, ranges), out);
    if speaks {
        eprintln!("slot: pad {}: gone", node.display());
    }
}

/// Until the pad is pulled out, when everything it held is let go.
fn read(mut from: impl Read, mut pad: Gamepad, out: &Held) {
    out.set(Some(pad.mask()));
    let mut buf = [0u8; EVENT_BYTES * 16];
    loop {
        match from.read(&mut buf) {
            Ok(n) if n > 0 => {
                for ev in buf[..n].chunks_exact(EVENT_BYTES).filter_map(decode) {
                    pad.feed(ev);
                }
                out.set(Some(pad.mask()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            _ => break,
        }
    }
    out.set(None);
}

/// The name a pad gives itself, for the log: short, and nothing that is not a letter or a sign.
fn plain(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::evdev::EV_KEY;

    fn press(code: u16, value: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; EVENT_BYTES];
        bytes[16..18].copy_from_slice(&EV_KEY.to_le_bytes());
        bytes[18..20].copy_from_slice(&code.to_le_bytes());
        bytes[20..].copy_from_slice(&value.to_le_bytes());
        bytes
    }

    /// A node that gives one read after the other, then goes as an unplugged one does. Notes
    /// what was held before each read.
    struct Node<'a> {
        reads: Vec<Vec<u8>>,
        held: &'a Held,
        seen: &'a mut Vec<Option<u16>>,
    }

    impl Read for Node<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.seen.push(self.held.get().map(|m| m.0));
            if self.reads.is_empty() {
                return Err(std::io::Error::from_raw_os_error(19));
            }
            let now = self.reads.remove(0);
            buf[..now.len()].copy_from_slice(&now);
            Ok(now.len())
        }
    }

    #[test]
    fn a_pad_pulled_out_lets_go_of_everything_and_can_come_back() {
        let (held, mut seen) = (Held::default(), Vec::new());
        assert_eq!(held.get(), None);
        for _ in 0..2 {
            let two = [press(0x130, 1), press(0x131, 1)].concat();
            let reads = vec![two, vec![0; 7], press(0x131, 0)];
            read(Node { reads, held: &held, seen: &mut seen }, Gamepad::default(), &held);
            assert_eq!(held.get(), None, "a button stayed down");
        }
        let (a, b) = (ButtonMask::A, ButtonMask::B);
        let once = [Some(0), Some(a | b), Some(a | b), Some(b)];
        assert_eq!(seen, [once, once].concat());
    }

    #[test]
    fn a_name_is_cut_and_cleaned_before_it_is_written() {
        let bad = format!("Pad\u{1b}[2J\n{}", "x".repeat(500));
        let shown = plain(&bad);
        assert!(shown.starts_with("Pad[2Jx") && shown.len() == 40, "{shown:?}");
    }

    const PAD: &str = "3000000000000 0 0 0 0";

    fn tree(nodes: &[(&str, &str, &str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (node, bus, key, abs) in nodes {
            let put = |path: PathBuf, body: &str| {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, body).unwrap();
            };
            let device = d.path().join("sys").join(node).join("device");
            put(d.path().join("dev").join(node), "");
            put(device.join("id/bustype"), &format!("{bus}\n"));
            put(device.join("capabilities/key"), &format!("{key}\n"));
            put(device.join("capabilities/abs"), &format!("{abs}\n"));
        }
        d
    }

    fn found(d: &tempfile::TempDir) -> (Option<String>, Vec<String>) {
        let (dev, sys) = (d.path().join("dev"), d.path().join("sys"));
        let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        (
            find(Keymap::BaseOs, &dev, &sys).map(name),
            Keymap::BaseOs.pick_devices(&dev, &sys).into_iter().map(name).collect(),
        )
    }

    #[test]
    fn the_consoles_buttons_and_the_pads_are_never_taken_for_each_other() {
        let own = ("event1", "0019", PAD, "3");
        assert_eq!(found(&tree(&[own])), (None, vec!["event1".into()]));
        let both = tree(&[own, ("event10", "0003", PAD, "3"), ("event9", "0005", PAD, "3")]);
        assert_eq!(found(&both), (Some("event9".into()), vec!["event1".into()]));
        // A console whose own buttons hang on its USB keeps them.
        assert_eq!(found(&tree(&[("event1", "0003", PAD, "3")])), (None, vec!["event1".into()]));
    }

    #[test]
    fn keyboards_mice_and_headsets_are_no_pads() {
        let own = ("event1", "0019", PAD, "3");
        let others = tree(&[
            own,
            ("event2", "0003", "3000000000000 0 0 0 40000000", "3"),
            ("event3", "0003", "3000000010000 0 0 0 0", "3"),
            ("event4", "0003", "c000000000000 0", "0"),
            ("event5", "0003", "100000000 0 0 0 0", "0"),
        ]);
        assert_eq!(found(&others).0, None);
        let numbered = tree(&[own, ("event5", "0003", "100000000 0 0 0 0", "3")]);
        assert_eq!(found(&numbered).0.as_deref(), Some("event5"));
    }

    #[test]
    fn a_pad_plugged_in_later_is_found_and_its_node_gone_is_no_crash() {
        let d = tree(&[("event1", "0019", PAD, "3")]);
        assert_eq!(found(&d).0, None);
        let late = tree(&[("event1", "0019", PAD, "3"), ("event2", "0003", PAD, "3")]);
        assert_eq!(found(&late).0.as_deref(), Some("event2"));
        let mut said = 0;
        let held = Held::default();
        follow(&late.path().join("sys"), &late.path().join("dev/event7"), &held, &mut said);
        assert_eq!(held.get(), None);
    }
}
