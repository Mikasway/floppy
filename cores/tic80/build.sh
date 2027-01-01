#!/bin/sh
# Builds TIC-80's own libretro core with zig, cmake and ninja (no Docker):
#
#   cores/tic80/build.sh WORKDIR [TARGET]
#
# TARGET   a zig target. Default: the H700 consoles' (Cortex-A53, glibc 2.31). Another one, such
#          as x86_64-windows-gnu, makes a core to run crates/slot/tests/tic80.rs with.
#
# WORKDIR gets out/tic80_libretro.so (.dll for Windows), out/tic80_libretro.so.meta and
# out/tic80-COMMIT.tar.gz, the source it was made from, without its libraries' tests and manuals: TIC-80 is MIT, but blip-buf, linked
# into it, is LGPL-2.1-or-later. git checks that source against the commit, its submodules
# included. Every script language of TIC-80 is in but three: Ruby and Janet, whose builds need Ruby
# and make on this computer, and Forth, which TIC-80 leaves out because it can reach any memory.
set -eu
RECIPE=$(cd "$(dirname "$0")" && pwd)
WORK=${1:?usage: $0 WORKDIR [TARGET]}
TARGET=${2:-aarch64-linux-gnu.2.31}
TAG=v1.4.1
COMMIT=b3dbd597eecfe6742f64001c2fe5ba6c1afe55d9
LANGS="lua lpeg moonscript yuescript wren squirrel pocketpy quickjs wasm3 gravity miniscript2"
# argparse is asked for, not used.
LIBS="blip-buf giflib libpng zlib zip jsmn argparse"

ZIG=${ZIG:-$(command -v zig 2> /dev/null || true)}
if [ -z "$ZIG" ]; then
	for py in python3 python; do
		d=$("$py" -c 'import os, ziglang; print(os.path.dirname(ziglang.__file__))' 2> /dev/null) || continue
		for z in "$d/zig.exe" "$d/zig"; do
			[ -f "$z" ] && { ZIG=$z; break 2; }
		done
	done
fi
[ -n "$ZIG" ] || { echo "zig not found: put it on the PATH or pip install ziglang" >&2; exit 1; }
for need in git cmake ninja; do
	command -v "$need" > /dev/null || { echo "$need not found" >&2; exit 1; }
done
ZIG=$(echo "$ZIG" | tr '\\' '/')

case "$TARGET" in
aarch64-*) SYSTEM=Linux CPU="-mcpu=cortex_a53" EXT=so ;;
*windows*) SYSTEM=Windows CPU="" EXT=dll LIBS="$LIBS dlfcn dirent naett" ;;
*) SYSTEM=Linux CPU="" EXT=so ;;
esac
LINK="-s"
# check-so.sh says why.
if [ "$EXT" = so ]; then
	LINK="$LINK -Wl,-z,nodelete"
	command -v readelf > /dev/null || { echo "readelf not found" >&2; exit 1; }
fi

mkdir -p "$WORK/out"
cd "$WORK"
if [ "$(git -C src rev-parse HEAD 2> /dev/null)" != "$COMMIT" ]; then
	rm -rf src
	git -c advice.detachedHead=false clone -q --depth 1 --branch "$TAG" \
		https://github.com/nesbox/TIC-80.git src
fi
[ "$(git -C src rev-parse HEAD)" = "$COMMIT" ] || { echo "$TAG is no longer $COMMIT" >&2; exit 1; }
paths=""
for v in $LANGS $LIBS; do paths="$paths vendor/$v"; done
# shellcheck disable=SC2086
git -C src submodule update -q --init --depth 1 --jobs 4 $paths
# Before the build, which writes in the source tree.
if [ ! -f "out/tic80-$COMMIT.tar.gz" ]; then
	rm -f out/source.part
	tar -czf out/source.part --exclude=.git --exclude=src/build/floppy --exclude='src/vendor/*/doc' --exclude='src/vendor/*/docs' \
		--exclude='src/vendor/*/test' --exclude='src/vendor/*/tests' --exclude='src/vendor/*/benchmarks' \
		--transform "s,^src,tic80-$COMMIT," src
	mv out/source.part "out/tic80-$COMMIT.tar.gz"
fi

# In the source tree, by git's name for it: TIC-80 patches Gravity there with git.
SRC=$(git -C src rev-parse --show-toplevel)
BUILD="$SRC/build/floppy"
# The date MiniScript says it was built on is the commit's, so two builds are the same file.
SOURCE_DATE_EPOCH=$(git -C src log -1 --format=%ct)
export SOURCE_DATE_EPOCH

HERE=$(pwd -W 2> /dev/null || pwd)
# After TIC-80's own -flto, whose link takes a quarter of an hour and fails for Windows.
OPT="-O2 -DNDEBUG -fno-lto"
cat > toolchain.cmake << CMAKE
set(CMAKE_SYSTEM_NAME $SYSTEM)
set(CMAKE_SYSTEM_PROCESSOR ${TARGET%%-*})
set(CMAKE_C_COMPILER "$ZIG" cc)
set(CMAKE_CXX_COMPILER "$ZIG" c++)
set(CMAKE_C_COMPILER_TARGET $TARGET)
set(CMAKE_CXX_COMPILER_TARGET $TARGET)
set(CMAKE_AR "$ZIG")
set(CMAKE_RANLIB "$ZIG")
foreach(l C CXX)
	set(CMAKE_\${l}_FLAGS_INIT "$CPU -fno-sanitize=undefined -Wno-date-time -ffile-prefix-map=$SRC=.")
endforeach()
set(CMAKE_USER_MAKE_RULES_OVERRIDE "$HERE/rules.cmake")
CMAKE
# zig's ar and ranlib are words after its name; CMake's own rules for Windows would be read over
# these in the toolchain file.
cat > rules.cmake << 'CMAKE'
foreach(l C CXX)
	set(CMAKE_${l}_ARCHIVE_CREATE "<CMAKE_AR> ar qc <TARGET> <OBJECTS>")
	set(CMAKE_${l}_ARCHIVE_APPEND "<CMAKE_AR> ar q <TARGET> <OBJECTS>")
	set(CMAKE_${l}_ARCHIVE_FINISH "<CMAKE_RANLIB> ranlib <TARGET>")
endforeach()
CMAKE
rm -rf "$BUILD"
cmake -S "$SRC" -B "$BUILD" -G Ninja -DCMAKE_TOOLCHAIN_FILE="$HERE/toolchain.cmake" \
	-DCMAKE_C_FLAGS_RELEASE="$OPT" -DCMAKE_CXX_FLAGS_RELEASE="$OPT" \
	-DCMAKE_BUILD_TYPE=Release -DBUILD_LIBRETRO=ON -DBUILD_SOKOL=OFF -DBUILD_SDL=OFF \
	-DBUILD_TOOLS=OFF -DBUILD_EDITORS=OFF -DBUILD_SURF=OFF \
	-DBUILD_WITH_ALL=ON -DBUILD_WITH_RUBY=OFF -DBUILD_WITH_JANET=OFF \
	-DCMAKE_SHARED_LINKER_FLAGS="$LINK"
ninja -C "$BUILD" -j "${JOBS:-4}" tic80_libretro
find "$BUILD" -name "tic80_libretro.$EXT" -exec cp {} "out/tic80_libretro.$EXT" \;
[ "$EXT" != so ] || sh "$RECIPE/check-so.sh" "out/tic80_libretro.so"
{
	echo "commit=$COMMIT"
	echo "source=https://github.com/nesbox/TIC-80/tree/$COMMIT"
	echo "recipe=cores/tic80/build.sh, zig $("$ZIG" version)"
	echo "target=$TARGET $CPU"
	git -C src submodule status $paths | sed -E 's/^.?([0-9a-f]+) ([^ ]+).*/submodule=\2 \1/'
} > "out/tic80_libretro.$EXT.meta"
sha256sum "out/tic80_libretro.$EXT"
