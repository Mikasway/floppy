# PPSSPP for Floppy

`ppsspp_libretro.so` is built from PPSSPP v1.20.4 (`build.sh`) with one fix,
`floppy.patch`: `retro_unload_game` and `retro_reset` wait for PPSSPP's boot thread
before freeing the PSP's memory, so ejecting or resetting a game in its first seconds no longer
crashes the frontend.

slot hands cores no GPU context, so PPSSPP renders in software at 480x272. slot-retro also keeps
the PPSSPP library mapped once loaded (`keep_mapped` in `libretro.rs`), as PPSSPP leaves
thread-exit hooks pointing into it.

PPSSPP's `assets` folder goes in `BIOS/PPSSPP/` on the card.

## Standalone PPSSPPSDL

`System/PPSSPP/PPSSPPSDL` on the card, the PPSSPP that plays PSP games with the GPU
(`card/System/external/psp.sh`), is also built here, from the same pinned PPSSPP v1.20.4:

    cores/ppsspp/build-sdl.sh WORKDIR SDL_SO MALI_SO

It runs on Linux and on Windows with Git Bash, and needs git, cmake, ninja, readelf and
zig (on the PATH, else the `ziglang` Python package). Everything it downloads and builds goes
in `WORKDIR`; a full build takes about 25 minutes. A run that stopped while getting PPSSPP's
sources leaves `WORKDIR/ppsspp-src` unfinished: the next run says so and stops, and that
folder has to be deleted first.

Two files come from the console's own OS, and only from there:

- `SDL_SO`: `libSDL2-2.0.so.0`, from `System/PPSSPP/lib/` on a Floppy card or in a release.
  It is Anbernic's SDL 2.28.5, whose "mali" video driver makes the GLES context.
  PPSSPPSDL links against it and runs with it.
- `MALI_SO`: `libmali.so.0`, from `/usr/lib/` on the console. It is only read for the
  names of its `egl*`/`gl*` functions. Stub `libEGL.so` / `libGLESv2.so` carrying them
  (sonames `libEGL.so.1` / `libGLESv2.so.2`) are linked against, because lld refuses
  libmali itself. At run time the real ones come from BaseOS's `/usr/lib`.

Pinned: PPSSPP tag `v1.20.4` (its submodules as that tag pins them), SDL `release-2.28.5`
headers (the version of the console's SDL) with a hand-written `sdl_config.h`, and the
Khronos EGL-Registry and OpenGL-Registry headers at fixed commits.

One fix, `floppy-sdl.patch`: `ASSETS_DIR` becomes a cmake cache variable. It is set to
`assets-1.20.4/`, relative to the working folder. `psp.sh` runs PPSSPP from `System/PPSSPP`,
so `assets-1.20.4/` is the first place it looks, before `<exe>/assets`. That older
folder, PPSSPP v1.19.3's, makes v1.20.4 rebuild its UI atlas on every frame (no
`ui_images/buttons.svg`), which leaves games at about 40 % speed.

`floppy-menu.patch` and the files of `floppy/` give it Floppy's menus. `floppy/` is laid out as
PPSSPP's own tree and copied into it; the patch only holds the lines that call it, the French
words and the colours PPSSPP has in its code.

- `UI/FloppyMenuView`: the menu MENU opens, drawn as Floppy's in-game menu (Resume, Save, Load,
  More, Eject), the slots with their date and picture, and the question before a state is
  overwritten. PPSSPP's pause screen keeps every rule: which states can be used, how they are
  written, how the game is left. More opens PPSSPP's full pause menu, with its cheats, its undo
  and its settings; the states it lists open on their picture, and saving over one asks there too. Nothing of it exists while the menu is closed.
- `UI/FloppyCanvas`, `UI/FloppyStatus`: rectangles and letters on whole pixels, battery and clock.
- `UI/FloppyResume`: the state Eject leaves for the next launch (below).
- `UI/FloppyHold`: MENU held for a second.
- `Core/FloppyAchievements`, `UI/FloppyPopup`: RetroAchievements (below), and the plate that says an unlock.
- `Common/Render/Text/FloppyTextDrawer`: PPSSPP's own pages in Floppy's letters, each pixel of a
  letter on whole pixels of the screen. A text Floppy has no letters for (Japanese) keeps PPSSPP's.
- `assets/themes/defaultthemes.ini`: Floppy's colours, the only theme shipped.
- `Common/Render/Text/FloppyFont.inc` and `assets/floppy-menu.png` are generated from Floppy's own
  letters, PSP slot and buttons (this repository's, GPL-3.0; PPSSPP is GPL-2.0 or later). After one of
  them changes, run `cargo run -p slot-ui --example export_ppsspp`; the test of the same example
  fails until then.

`psp.sh` tells the menu Floppy's look through the environment: `FLOPPY_APPEARANCE`,
`FLOPPY_BATTERY`, `FLOPPY_CLOCK_24H`, `TZ`, and `FLOPPY_GAME_PICTURE`, the picture of the game slot
leaves in `/run/slot-game.png`. Any of them may be missing.

States are PPSSPP's normal slots, in `Saves/PSP/PPSSPP_STATE`. Their backups follow PPSSPP's
Savestate slot backups setting.

Eject leaves at once when it has just written the state the next launch goes on from (below). It
asks PPSSPP's own question (over five minutes without a save, by default) when resume is off, when a state cannot be
used (hardcore mode, a network game) or is not recommended by PPSSPP for this game, and when the card refused the state: the menu then comes back
and says so. MENU held for a second during the game does what Eject does, and always asks when no
state was written.

Resume is off unless the card has `Config/psp-resume-state` and Floppy's "resume on insert" setting is on
(`resume_insert=1` in `Config/slot.state`). Then Eject first writes Floppy's own
state for the game, `<game>.floppy-resume.ppst` in `PPSSPP_STATE`, apart from the
numbered slots: the player's states are never written or loaded by it. The next
launch loads that state, shows "Auto Load Savestate", and deletes it, so a session
that ends another way (power cut, crash) starts the game as usual. A missing or
unreadable state also starts the game as usual, never from another state. With
resume off, `psp.sh` deletes those files, so an old one is never resumed later.
slot does not tell `psp.sh` when it asks for a clean start of one game, so PPSSPP
still resumes then.

RetroAchievements: slot leaves the game's achievements in `/run/slot-achievements`
(`crates/slot-achievements/src/outside.rs`), which `psp.sh` names in `FLOPPY_ACHIEVEMENTS` and deletes
after the game. PPSSPP's own rc_client follows them, and every request it would send is answered
from that file: no network, no account name, no token. An unlock is added to `psp-unlocks.txt`, beside
the account's unlocks on the card. slot takes that journal in when it starts again, and sends it as
it does for every console. Without that file PPSSPP's own RetroAchievements settings and
account work as before; with it they are neither read nor changed. `FLOPPY_HARDCORE=1`, Floppy's
hardcore setting, bars loading states, rewind, cheats and slow motion in any PSP game. PPSSPP
would also delete an Eject state left to resume from: `psp.sh` tells it resume is off, so the state is
neither loaded nor deleted. Once the game has saved past it, in hardcore or not, `psp.sh` moves it to
`Backups/saves/<day>/Saves/PSP/PPSSPP_STATE/`, and never lets PPSSPP at one it could not move. To load
one again, copy it from there to `Saves/PSP/PPSSPP_STATE/<game>_0.ppst`, the first slot, if that is free.

`test-achievements.sh WORKDIR/ppsspp-src` runs that code under PPSSPP's rc_client on this computer, in
half a minute.

The cmake options that are not obvious:

- `-DUSING_GLES2=ON -DUSING_EGL=OFF -DUSING_FBDEV=OFF`: the GLES context comes from
  `SDL_GL_CreateContext` (the "mali" driver of the SDL), not from PPSSPP's own EGL code.
- `-DVULKAN=OFF -DUSING_X11_VULKAN=OFF -DUSE_WAYLAND_WSI=OFF`: OpenGL ES only, no X11 or
  Wayland on the console.
- `-DUSE_SYSTEM_LIBSDL2=ON -DSDL2_LIBRARY=… -DSDL2_INCLUDE_DIR=…`: link against the console's SDL.
- `-DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON`: glslang's precompiled headers break with zig.
- `-DCMAKE_INSTALL_PREFIX=/usr`, run with `MSYS_NO_PATHCONV=1`, so that Git Bash does not
  turn it into a Windows path.
- `-DCMAKE_SKIP_BUILD_RPATH=ON` and the linker flags
  `-Wl,--allow-shlib-undefined -Wl,-s -Wl,-rpath,$ORIGIN/lib`: stripped, and the libraries
  are found in `System/PPSSPP/lib/` next to the program. The stubs and the SDL leave
  symbols undefined at link time.
- zig targets `aarch64-linux-gnu.2.31`, so the program runs with the glibc of BaseOS and of
  `lib/`. `-Wno-date-time` is needed because libpng uses `__DATE__`.

The result is `WORKDIR/out/PPSSPPSDL` and `WORKDIR/out/assets-1.20.4/`, which is PPSSPP's
`assets` without `debugger/`. `tools/make-release.sh` puts both in `System/PPSSPP`
(`PPSSPP_SDL=WORKDIR/out`). The build stops if the program contains "deeplayer": that is
Anbernic's display driver, which only Anbernic's PPSSPPSDL names, so a binary that has it
is not this one.

`tools/make-release.sh` prints the sha256 of the PPSSPPSDL it puts in the release. Write it
in the release notes, so that the binary in a release can be traced back to its build.
