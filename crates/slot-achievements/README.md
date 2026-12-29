# slot-achievements

Softcore RetroAchievements for Floppy, ported from slot for Android.

- The emulation thread only copies the game's RAM into a bounded, nonblocking queue
  (`core.rs`); a worker evaluates it with the vendored rcheevos runtime (`runtime.rs`,
  `runtime.c`), and records unlocks on the card first (`storage.rs`).
- PlayStation has too much RAM to copy at each frame: its achievements are evaluated on the
  emulation thread, in the core's own memory (`direct.rs`, `direct.c`). The worker still activates
  them and records the unlocks. An achievement whose pointer leaves the memory is held back, alone.
- Another worker talks to retroachievements.org (`network.rs`) only while the console is online:
  on Floppy a game turns Wi-Fi off, so unlocks are sent and the library is prepared on the shelf.
- Every ROM of the library on a supported console is identified (`library.rs`): GB/GBC, GBA, NES,
  Super Nintendo, Mega Drive, Master System, Game Gear, Neo Geo and PlayStation. A cartridge kept
  in a .zip is hashed by its decompressed ROM; a Neo Geo .zip is a FinalBurn Neo set, known by its
  name.
- A disc is known by its boot executable (`disc_hash.rs`), read by sectors (`disc.rs`) from a .cue,
  a bare image, a .chd (`disc_chd.rs`, the only reader of that format) or the first disc of an
  .m3u. `cargo run --example disc_hash -- <disc>` prints the hash and the time it took.
- Badges are cached for the shelf, the achievements sheet and the unlock popup (`badges.rs`).

Account: `Config/retroachievements.toml` (see `retroachievements.toml.example`), or Sign In
under Tools > RetroAchievements on the console. Only the username and token are kept; the
password never is. Sign Out removes the token.
Caches live in `Saves/RetroAchievements/<md5 of the username>/`.
