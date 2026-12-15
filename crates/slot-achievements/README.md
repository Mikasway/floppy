# slot-achievements

Softcore RetroAchievements for Floppy, ported from slot for Android.

- The emulation thread only copies the game's RAM into a bounded, nonblocking queue
  (`core.rs`); a worker evaluates it with the vendored rcheevos runtime (`runtime.rs`,
  `runtime.c`), and records unlocks on the card first (`storage.rs`).
- Another worker talks to retroachievements.org (`network.rs`) only while the console is online:
  on Floppy a game turns Wi-Fi off, so unlocks are sent and the library is prepared on the shelf.
- Every ROM of the library on a supported console is identified (`library.rs`): GB/GBC, GBA, NES,
  Super Nintendo, Mega Drive, Master System, Game Gear and Neo Geo. A cartridge kept in a .zip is
  hashed by its decompressed ROM; a Neo Geo .zip is a FinalBurn Neo set, known by its name.
- Badges are cached for the shelf, the achievements sheet and the unlock popup (`badges.rs`).

Account: `Config/retroachievements.toml` (see `retroachievements.toml.example`), or Sign In
under Tools > RetroAchievements on the console. Only the username and token are kept; the
password never is. Sign Out removes the token.
Caches live in `Saves/RetroAchievements/<md5 of the username>/`.
