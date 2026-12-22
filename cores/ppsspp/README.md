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

`floppy-pause-menu.patch` adds a lab mode to the same executable. Create
`Config/psp-pause-menu` on a test card and launch a PSP game from Floppy.
MENU opens the panel with Resume focused. MENU or Back resumes the game.
Save State and Load State use PPSSPP's normal slots in `Saves/PSP/PPSSPP_STATE`.
The load list shows existing states. Saving over an existing state asks for
confirmation. Eject uses PPSSPP's normal exit path, including any unsaved-progress
confirmation, to return to the shelf.

PPSSPP menu opens the full pause interface. It includes the native state
backup and undo controls, cheats when enabled in Settings, and the shader
picker under Display layout & effects. State slot backups use PPSSPP's
Savestate slot backups setting and live beside the manual states.

Resume is off unless the card has both `Config/psp-pause-menu` and
`Config/psp-resume-state`, and Floppy's "resume on insert" setting is on
(`resume_insert=1` in `Config/slot.state`). Then Eject first writes Floppy's own
state for the game, `<game>.floppy-resume.ppst` in `PPSSPP_STATE`, apart from the
numbered slots: the player's states are never written or loaded by it. The next
launch loads that state, shows "Auto Load Savestate", and deletes it, so a session
that ends another way (power cut, crash) starts the game as usual. A missing or
unreadable state also starts the game as usual, never from another state. With
resume off, `psp.sh` deletes those files, so an old one is never resumed later.
slot does not tell `psp.sh` when it asks for a clean start of one game, so PPSSPP
still resumes then. Without the panel marker, PPSSPP is unchanged.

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
