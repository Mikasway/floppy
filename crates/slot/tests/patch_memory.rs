//! The memory a patch takes: the original and the game made, never what the patch says it
//! needs. Alone in its file: the allocator counts for the whole program.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use slot::patch::{bps::apply, bps::Refusal, launch::playable};
use slot_store::{scan, Cart};

#[path = "common/patches.rs"]
mod patches;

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

fn peak_of(run: impl FnOnce()) -> usize {
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    run();
    PEAK.load(Relaxed) - before
}

const MIB: usize = 1024 * 1024;
const GAME: usize = 32 * MIB;

#[test]
fn a_patched_game_takes_two_copies_and_a_lie_takes_none() {
    // The biggest GBA cartridge, all but its first bytes copied from the original.
    let rom = vec![7u8; GAME];
    let mut game = rom.clone();
    game[..4].copy_from_slice(b"abcd");
    for (file, small) in [
        ("FR.bps", patches::bps_keeping(&rom, &game, 4)),
        ("FR.ups", patches::ups(&rom, &game)),
        ("FR.ips", patches::ips(0, b"abcd", None)),
    ] {
        assert!(small.len() < 100);
        let d = tempfile::tempdir().unwrap();
        patches::put(d.path(), "Games/GBA/Big.gba", &rom);
        patches::put(d.path(), &format!("Patches/GBA/Big/{file}"), &small);
        let cart = scan(d.path()).unwrap().remove(0);
        let cart = Cart {
            stem: "Big [FR]".into(),
            ..cart
        };
        let out = d.path().join("out");
        let peak = peak_of(|| {
            playable(d.path(), &cart, &out, &Default::default()).unwrap();
        });
        println!("{file}: peak for a 32 MiB game: {} KiB", peak / 1024);
        assert!(std::fs::read(out.join("Big [FR].gba")).unwrap() == game, "{file}");
        assert!(peak < 2 * GAME + MIB, "{file}: {peak}");
    }

    // A Neo Geo game is made on the card: neither it nor its original is ever in memory.
    for (file, small) in [
        ("FR.bps", patches::bps_keeping(&rom, &game, 4)),
        ("FR.ups", patches::ups(&rom, &game)),
        ("FR.ips", patches::ips(0, b"abcd", None)),
    ] {
        let d = tempfile::tempdir().unwrap();
        patches::put(d.path(), "Games/NEOGEO/Big.neo", &rom);
        patches::put(d.path(), &format!("Patches/NEOGEO/Big/{file}"), &small);
        let cart = scan(d.path()).unwrap().remove(0);
        let cart = Cart {
            stem: "Big [FR]".into(),
            ..cart
        };
        let mut made = None;
        let peak = peak_of(|| {
            made = playable(d.path(), &cart, &d.path().join("out"), &Default::default()).ok();
        });
        println!("{file}: peak on the card: {} KiB", peak / 1024);
        assert!(std::fs::read(made.unwrap()).unwrap() == game, "{file}");
        assert!(peak < 4 * MIB, "{file}: {peak}");
    }

    // A game said to be huge, by a patch whose own sum is right.
    for size in [64 * MIB + 1, usize::MAX >> 8] {
        let lie = patches::saying(b"tiny", size);
        let peak = peak_of(|| assert_eq!(apply(b"tiny", &lie), Err(Refusal::TooBig)));
        assert!(peak < 1024, "{peak} for {size}");
    }
}
