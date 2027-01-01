#!/bin/sh
# Builds Nodosumi, the Dreamcast's core, with Floppy's patches, with zig, cmake and ninja (no
# Docker):
#
#   cores/nodosumi/build.sh WORKDIR          the H700 consoles' core (Cortex-A53, glibc 2.31)
#   cores/nodosumi/build.sh WORKDIR test     its tests for x86_64 Linux: WORKDIR/build-test/retest
#
# WORKDIR gets out/nodosumi_libretro.so, out/nodosumi_libretro.so.meta and
# out/nodosumi-COMMIT.tar.gz, the GPL-3.0 corresponding source, patches applied.
set -eu
WORK=${1:?usage: $0 WORKDIR [test]}
WHAT=${2:-core}
PATCHES=$(cd "$(dirname "$0")" && pwd)/patches
TAG=v1.4.0
COMMIT=70c5be7b1cd0a2a0d497ad7fcae735784dbbe8a5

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
for need in git cmake ninja patch; do
	command -v "$need" > /dev/null || { echo "$need not found" >&2; exit 1; }
done
ZIG=$(echo "$ZIG" | tr '\\' '/')

mkdir -p "$WORK/out"
cd "$WORK"
rm -rf src
git -c advice.detachedHead=false clone -q --depth 1 --branch "$TAG" --config core.autocrlf=false \
	https://github.com/cloudwithax/nodosumi.git src
[ "$(git -C src rev-parse HEAD)" = "$COMMIT" ] || { echo "$TAG is no longer $COMMIT" >&2; exit 1; }
for p in "$PATCHES"/*.patch; do
	patch -s -d src -p1 < "$p"
done
tar -czf out/source.part --exclude=.git --transform "s,^src,nodosumi-$COMMIT," src
mv out/source.part "out/nodosumi-$COMMIT.tar.gz"

HERE=$(pwd -W 2> /dev/null || pwd) # C:/... form on Windows, which zig wants
SRC="$HERE/src"
case "$WHAT" in
test) TARGET=x86_64-linux-gnu.2.31 CPU="" BUILD=build-test NINJA=retest SET="-DBUILD_TESTS=ON" ;;
*) TARGET=aarch64-linux-gnu.2.31 CPU="-mcpu=cortex_a53" BUILD=build NINJA=nodosumi SET="-DA64_JIT=ON" ;;
esac
cat > "$BUILD.cmake" << CMAKE
set(CMAKE_SYSTEM_NAME Linux)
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
# zig's ar and ranlib are words after its name.
cat > rules.cmake << 'CMAKE'
foreach(l C CXX)
	set(CMAKE_${l}_ARCHIVE_CREATE "<CMAKE_AR> ar qc <TARGET> <OBJECTS>")
	set(CMAKE_${l}_ARCHIVE_APPEND "<CMAKE_AR> ar q <TARGET> <OBJECTS>")
	set(CMAKE_${l}_ARCHIVE_FINISH "<CMAKE_RANLIB> ranlib <TARGET>")
endforeach()
CMAKE
rm -rf "$BUILD"
# The policy is for CMake 4, which refuses what the vendored libraries ask for.
cmake -S "$SRC" -B "$BUILD" -G Ninja -DCMAKE_TOOLCHAIN_FILE="$HERE/$BUILD.cmake" \
	-DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DCMAKE_BUILD_TYPE=Release -DBUILD_LIBRETRO=ON $SET \
	-DCMAKE_SHARED_LINKER_FLAGS=-s
ninja -C "$BUILD" -j "${JOBS:-4}" "$NINJA"
[ "$WHAT" = test ] && { echo "run $WORK/$BUILD/retest on Linux"; exit 0; }
cp "$BUILD/nodosumi_libretro.so" out/
{
	echo "commit=$COMMIT"
	echo "source=https://github.com/cloudwithax/nodosumi/tree/$COMMIT"
	echo "recipe=cores/nodosumi/build.sh, zig $("$ZIG" version)"
	echo "target=$TARGET $CPU"
	(cd "$PATCHES" && sha256sum -- *.patch) | sed -E 's/^([0-9a-f]+) .(.*)/patch=\2 sha256:\1/'
} > out/nodosumi_libretro.so.meta
sha256sum out/nodosumi_libretro.so
