#!/bin/sh
# Builds PPSSPPSDL, the standalone PPSSPP v1.20.4 that Floppy ships in System/PPSSPP (SDL,
# OpenGL ES on the Mali GPU), for the H700 consoles (aarch64, glibc >= 2.31):
#
#   cores/ppsspp/build-sdl.sh WORKDIR SDL_SO MALI_SO
#
# WORKDIR   where everything is downloaded and built. The result is WORKDIR/out/PPSSPPSDL and
#           WORKDIR/out/assets-1.20.4/, the two things tools/make-release.sh puts in
#           System/PPSSPP (PPSSPP_SDL=WORKDIR/out). Delete WORKDIR to start again from scratch.
# SDL_SO    libSDL2-2.0.so.0 from the card or a release (System/PPSSPP/lib/): Anbernic's SDL
#           2.28.5 with its "mali" video driver, which PPSSPPSDL links against and runs with.
# MALI_SO   libmali.so.0 from the console (/usr/lib/), only read for the names of its GL
#           functions: stub libEGL/libGLESv2 carrying them are made to link against.
#
# Needs git, cmake, ninja, readelf (or $READELF), and zig: $ZIG, else zig on the PATH,
# else the ziglang Python package (python3 -m ziglang, as tools/build-geolith.py does).
# Runs on Linux, and on Windows with Git Bash. README.md says why each option is there.
set -eu
usage="usage: $0 WORKDIR SDL_SO MALI_SO"
WORK=${1:?$usage}
SDL_SO=${2:?$usage}
MALI_SO=${3:?$usage}
HERE=$(cd "$(dirname "$0")" && pwd)
for f in "$SDL_SO" "$MALI_SO"; do
	[ -f "$f" ] || { echo "not found: $f" >&2; exit 1; }
done
SDL_SO="$(cd "$(dirname "$SDL_SO")" && pwd)/$(basename "$SDL_SO")"
MALI_SO="$(cd "$(dirname "$MALI_SO")" && pwd)/$(basename "$MALI_SO")"
READELF=${READELF:-readelf}
for tool in git cmake ninja "$READELF"; do
	command -v "$tool" > /dev/null 2>&1 || { echo "$tool not found on the PATH" >&2; exit 1; }
done

WIN=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) WIN=1 ;; esac

# zig as one program path, which the compiler wrappers below call.
if [ -z "${ZIG:-}" ]; then
	ZIG=$(command -v zig 2> /dev/null || true)
fi
if [ -z "$ZIG" ]; then
	for py in python3 python; do
		d=$("$py" -c 'import os, ziglang; print(os.path.dirname(ziglang.__file__))' 2> /dev/null) || continue
		for z in "$d/zig" "$d/zig.exe"; do
			[ -f "$z" ] && { ZIG=$z; break 2; }
		done
	done
fi
[ -n "$ZIG" ] || { echo "zig not found: put it on the PATH or pip install ziglang" >&2; exit 1; }
[ -n "$WIN" ] && ZIG=$(cygpath -m "$ZIG")

mkdir -p "$WORK"
cd "$WORK"
W=$(pwd -W 2> /dev/null || pwd) # C:/... form on Windows, which cmake and zig want

# 1. Sources and headers, all pinned. PPSSPP's submodules are pinned by its own tag; armips has
#    one of its own (ext/filesystem).
pin() { # DIR COMMIT: the checkout is the one this recipe was made with
	[ "$(git -C "$1" rev-parse HEAD)" = "$2" ] || { echo "$1 is not at $2" >&2; exit 1; }
}
fetch() { # URL COMMIT DIR: one commit, without history
	[ -d "$3" ] && return 0
	git init -q "$3"
	git -C "$3" fetch -q --depth 1 "$1" "$2"
	git -C "$3" -c advice.detachedHead=false checkout -q FETCH_HEAD
}
# The marker is written once the clone, its submodules and the patch are all done: a tree left
# by a run that stopped halfway would build without ASSETS_DIR, and nothing would tell.
if [ -d ppsspp-src ] && [ ! -f ppsspp-src.ready ]; then
	echo "ppsspp-src was not finished by an earlier run: delete $W/ppsspp-src and run again" >&2
	exit 1
fi
[ -d ppsspp-src ] || {
	git -c advice.detachedHead=false clone --depth 1 --branch v1.20.4 https://github.com/hrydgard/ppsspp ppsspp-src
	(cd ppsspp-src && git submodule update --init --depth 1 && cd ext/armips && git submodule update --init --depth 1)
	(cd ppsspp-src && git apply "$HERE/floppy-sdl.patch")
	touch ppsspp-src.ready
}
pin ppsspp-src fa50bb1976065c4f8b1b47af227d367fe9771555
# Each patch extends the previous one. Detect the last applied patch before
# checking earlier versions of the same lines in a cached source tree.
if ! git -C ppsspp-src apply --ignore-space-change --reverse --check "$HERE/floppy-ppsspp-menu.patch" 2>/dev/null; then
	if ! git -C ppsspp-src apply --ignore-space-change --reverse --check "$HERE/floppy-save-state.patch" 2>/dev/null; then
		if ! git -C ppsspp-src apply --ignore-space-change --reverse --check "$HERE/floppy-pause-menu.patch" 2>/dev/null; then
			git -C ppsspp-src apply --ignore-space-change "$HERE/floppy-pause-menu.patch"
		fi
		git -C ppsspp-src apply --ignore-space-change "$HERE/floppy-save-state.patch"
	fi
	git -C ppsspp-src apply --ignore-space-change "$HERE/floppy-ppsspp-menu.patch"
fi
mkdir -p dl
[ -d dl/SDL2 ] || git -c advice.detachedHead=false clone --depth 1 --branch release-2.28.5 https://github.com/libsdl-org/SDL dl/SDL2
pin dl/SDL2 15ead9a40d09a1eb9972215cceac2bf29c9b77f6
fetch https://github.com/KhronosGroup/EGL-Registry aa39a34729e6d20b0b982e279c351976a5c91075 dl/EGL-Registry
pin dl/EGL-Registry aa39a34729e6d20b0b982e279c351976a5c91075
fetch https://github.com/KhronosGroup/OpenGL-Registry 6af574a14089ccfee87efe230ebcdd8742859813 dl/OpenGL-Registry
pin dl/OpenGL-Registry 6af574a14089ccfee87efe230ebcdd8742859813

# 2. SDL headers with a hand-written SDL_config.h (the console's SDL is prebuilt), and the
#    Khronos EGL/KHR/GLES2/GLES3 headers.
mkdir -p sdlinc/SDL2 khr
cp dl/SDL2/include/*.h sdlinc/SDL2/
cp "$HERE/sdl_config.h" sdlinc/SDL2/SDL_config.h
cp -r dl/EGL-Registry/api/EGL dl/EGL-Registry/api/KHR dl/OpenGL-Registry/api/GLES2 dl/OpenGL-Registry/api/GLES3 khr/

# 3. zig wrappers and the cmake toolchain file. -Wno-date-time: libpng uses __DATE__, which zig
#    makes an error.
mkdir -p tc
if [ -n "$WIN" ]; then
	printf '@"%s" cc -target aarch64-linux-gnu.2.31 -Wno-date-time %%*\r\n' "$ZIG" > tc/zcc.cmd
	printf '@"%s" c++ -target aarch64-linux-gnu.2.31 -Wno-date-time %%*\r\n' "$ZIG" > tc/zcxx.cmd
	printf '@"%s" ar %%*\r\n' "$ZIG" > tc/zar.cmd
	printf '@"%s" ranlib %%*\r\n' "$ZIG" > tc/zranlib.cmd
	ext=.cmd
else
	printf '#!/bin/sh\nexec "%s" cc -target aarch64-linux-gnu.2.31 -Wno-date-time "$@"\n' "$ZIG" > tc/zcc
	printf '#!/bin/sh\nexec "%s" c++ -target aarch64-linux-gnu.2.31 -Wno-date-time "$@"\n' "$ZIG" > tc/zcxx
	printf '#!/bin/sh\nexec "%s" ar "$@"\n' "$ZIG" > tc/zar
	printf '#!/bin/sh\nexec "%s" ranlib "$@"\n' "$ZIG" > tc/zranlib
	chmod +x tc/zcc tc/zcxx tc/zar tc/zranlib
	ext=""
fi
cat > tc/toolchain.cmake <<TC
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR aarch64)
set(CMAKE_C_COMPILER $W/tc/zcc$ext)
set(CMAKE_CXX_COMPILER $W/tc/zcxx$ext)
set(CMAKE_ASM_COMPILER $W/tc/zcc$ext)
set(CMAKE_AR $W/tc/zar$ext CACHE FILEPATH "")
set(CMAKE_RANLIB $W/tc/zranlib$ext CACHE FILEPATH "")
set(CMAKE_FIND_ROOT_PATH $W/linklib)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE BOTH)
include_directories(SYSTEM $W/khr)
link_directories($W/linklib)
include_directories(SYSTEM $W/sdlinc)
TC

# 4. Link-time libraries: the console's SDL, and stub libEGL/libGLESv2 carrying the names of
#    libmali's functions (BaseOS's libEGL.so.1/libGLESv2.so.2 are empty forwarders to libmali,
#    and lld refuses libmali.so.0 itself: "invalid local symbol '__end__' in global part").
mkdir -p linklib stubs
cp "$SDL_SO" linklib/libSDL2-2.0.so.0
"$READELF" --dyn-syms -W "$MALI_SO" | awk '$4=="FUNC" && $7!="UND" {print $8}' \
	| sed 's/@.*//' | sort -u > stubs/mali-funcs.txt
grep '^egl' stubs/mali-funcs.txt | awk '{print "void "$1"(void){}"}' > stubs/egl.c
grep '^gl' stubs/mali-funcs.txt | awk '{print "void "$1"(void){}"}' > stubs/gles.c
"$ZIG" cc -target aarch64-linux-gnu.2.31 -shared -fno-builtin -w -Wl,-soname,libEGL.so.1 -o linklib/libEGL.so stubs/egl.c
"$ZIG" cc -target aarch64-linux-gnu.2.31 -shared -fno-builtin -w -Wl,-soname,libGLESv2.so.2 -o linklib/libGLESv2.so stubs/gles.c

# 5. Configure and build. MSYS_NO_PATHCONV keeps Git Bash from turning /usr into a Windows path.
mkdir -p build
(
	cd build
	MSYS_NO_PATHCONV=1 cmake ../ppsspp-src -G Ninja -DCMAKE_TOOLCHAIN_FILE="$W/tc/toolchain.cmake" \
		-DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DCMAKE_DISABLE_PRECOMPILE_HEADERS=ON \
		-DASSETS_DIR=assets-1.20.4/ \
		-DSDL2_LIBRARY="$W/linklib/libSDL2-2.0.so.0" -DSDL2_INCLUDE_DIR="$W/sdlinc/SDL2" -DUSE_SYSTEM_LIBSDL2=ON \
		-DUSING_GLES2=ON -DUSING_EGL=OFF -DUSING_FBDEV=OFF -DVULKAN=OFF -DUSING_X11_VULKAN=OFF -DUSE_WAYLAND_WSI=OFF \
		-DUSE_DISCORD=OFF -DUSE_MINIUPNPC=OFF -DUSE_SYSTEM_LIBPNG=OFF -DUSE_SYSTEM_FFMPEG=OFF -DUSE_SYSTEM_ZSTD=OFF \
		-DUSE_SYSTEM_LIBZIP=OFF -DUSE_SYSTEM_FREETYPE=OFF -DUSE_SYSTEM_LIBCHDR=OFF -DUNITTEST=OFF -DHEADLESS=OFF -DARM64=ON \
		-DCMAKE_SKIP_BUILD_RPATH=ON '-DCMAKE_EXE_LINKER_FLAGS=-Wl,--allow-shlib-undefined -Wl,-s -Wl,-rpath,$ORIGIN/lib'
	ninja PPSSPPSDL
)

# 6. The result: the program and its assets (without the web debugger's).
rm -rf out
mkdir -p out
cp build/PPSSPPSDL out/PPSSPPSDL
cp -R build/assets out/assets-1.20.4
rm -rf out/assets-1.20.4/debugger
# Anbernic's own PPSSPPSDL names /sys/class/deeplayer (its display driver); Floppy's never does,
# so the check tells a build of this recipe from Anbernic's binary.
if grep -q deeplayer out/PPSSPPSDL; then
	echo "deeplayer found in out/PPSSPPSDL: not Floppy's build" >&2
	exit 1
fi
echo "built $W/out/PPSSPPSDL and $W/out/assets-1.20.4/"
