//! The memory taken by the .m3u files of a folder, whatever they list. Alone in its file: the
//! allocator counts for the whole program.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use slot_store::{check_card, scan, CardCheck, Visibility};

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let live = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
        PEAK.fetch_max(live, Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        System.dealloc(at, layout)
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The most `run` held at once, in KiB, past what was held before it.
fn peak_of(run: impl FnOnce()) -> usize {
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    run();
    (PEAK.load(Relaxed) - before) / 1024
}

const LISTS: usize = 50;
const LIST_BYTES: usize = 64 * 1024;
const MAX_KIB: usize = 4 * 1024;
const STRANGERS: usize = 3000;
const STRANGERS_KIB: usize = 512;

/// A card of [`LISTS`] full .m3u files, each starting from a disc that is there.
fn card(list: impl Fn(usize) -> Vec<u8>) -> tempfile::TempDir {
    let card = tempfile::tempdir().unwrap();
    let dir = card.path().join("Games/PS1");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.chd"), b"x").unwrap();
    for n in 0..LISTS {
        let mut bytes = list(n);
        bytes.truncate(LIST_BYTES);
        assert_eq!(bytes.len(), LIST_BYTES);
        std::fs::write(dir.join(format!("{n}.m3u")), bytes).unwrap();
    }
    card
}

fn peaks(root: &Path) -> [usize; 2] {
    let shelf = peak_of(|| assert_eq!(scan(root).unwrap().len(), LISTS));
    let check = peak_of(|| {
        let stop = AtomicBool::new(false);
        match check_card(root, &Visibility::default(), &stop, &mut |_, _| {}) {
            CardCheck::Done(report) => assert_eq!(report.games, LISTS),
            other => panic!("{other:?}"),
        }
    });
    [shelf, check]
}

#[test]
fn what_the_m3u_files_list_is_not_kept() {
    let one_long_name =
        card(|n| [format!("a.chd\n{n}").into_bytes(), vec![0xff; LIST_BYTES]].concat());
    // The check of one game stops at its 32nd disc: past it, only the folder's reading counts.
    let many_short_names = card(|n| {
        let names = (0..LIST_BYTES / 8).map(|line| format!("{n:x}-{line:x}.chd\n"));
        "a.chd\n".repeat(33).into_bytes().into_iter().chain(names.flat_map(String::into_bytes)).collect()
    });
    let kib = [peaks(one_long_name.path()), peaks(many_short_names.path())];
    println!("peaks in KiB, [shelf, check] for a long name then short ones: {kib:?}");
    assert!(kib.iter().flatten().all(|&kib| kib < MAX_KIB), "{kib:?}");

    // Nor are the names of the files the shelf does not show: hidden, or of no console.
    for (start, end) in [(".", ".chd"), ("", ".txt")] {
        let card = card(|_| b"a.chd\n".repeat(LIST_BYTES / 6 + 1));
        for n in 0..STRANGERS {
            let name = format!("{start}{n:0>150}{end}");
            std::fs::write(card.path().join("Games/PS1").join(name), b"").unwrap();
        }
        let kib = peaks(card.path());
        println!("peaks in KiB, [shelf, check] beside {STRANGERS} {start}*{end}: {kib:?}");
        assert!(kib.iter().all(|&kib| kib < STRANGERS_KIB), "{start}*{end}: {kib:?}");
    }
}
