#!/bin/sh
# Builds DSperate's slot_ds.so for the H700 consoles with zig alone (no Docker, no cmake), as
# tools/make-release.sh does:
#
#   cores/dsperate/build-zig.sh WORKDIR
#
# WORKDIR gets out/slot_ds.so, out/slot_ds.so.meta and out/dsperate-COMMIT.tar.gz, the
# GPL-3.0 corresponding source. The commit and its patches are the ones build.sh uses.
# patches-clang/ lets clang, which zig is, take code written for GCC. Unlike build.sh, it has no Vulkan headers: the opt-in GPU 3D raster keeps only OpenGL ES.
set -eu
WORK=${1:?usage: $0 WORKDIR}
HERE=$(cd "$(dirname "$0")" && pwd)
COMMIT=$(sed -n 's/^ *DSPERATE_COMMIT: *//p' "$HERE/../../taskfile.yml" | tr -d '\r')
[ -n "$COMMIT" ] || { echo "no DSPERATE_COMMIT in taskfile.yml" >&2; exit 1; }
SHA256=09d6bcd0282ead79a25bd1198ed71e60412a22fbdc105fd14e6a5fe8de0e3c01

ZIG=${ZIG:-$(command -v zig 2> /dev/null || true)}
if [ -z "$ZIG" ]; then
	for py in python3 python; do
		d=$("$py" -c 'import os, ziglang; print(os.path.dirname(ziglang.__file__))' 2> /dev/null) || continue
		for z in "$d/zig" "$d/zig.exe"; do
			[ -f "$z" ] && { ZIG=$z; break 2; }
		done
	done
fi
[ -n "$ZIG" ] || { echo "zig not found: put it on the PATH or pip install ziglang" >&2; exit 1; }

mkdir -p "$WORK/out"
cd "$WORK"
W=$(pwd -W 2> /dev/null || pwd) # C:/... form on Windows, which zig wants
TARBALL="out/dsperate-$COMMIT.tar.gz"
[ -f "$TARBALL" ] || curl -fsSL -o "$TARBALL" "https://github.com/beebono/DSperate/archive/$COMMIT.tar.gz"
echo "$SHA256  $TARBALL" | sha256sum -c -
rm -rf "DSperate-$COMMIT" obj shim
tar -xzf "$TARBALL"
for p in "$HERE"/patches/*.patch "$HERE"/patches-clang/*.patch; do
	patch -s -d "DSperate-$COMMIT" -p1 < "$p"
done
cp -R "$HERE/shim" shim
mkdir obj
C="$W/DSperate-$COMMIT/src/core"

# The Cortex-A53 is ARMv8.0: code made for a newer one (cortex-a55) dies with SIGILL at load.
TARGET="-target aarch64-linux-gnu.2.28 -mcpu=cortex_a53"
FLAGS="$TARGET -O3 -DNDEBUG -fPIC -fno-stack-protector -fno-sanitize=undefined -U_FORTIFY_SOURCE
 -I$W/DSperate-$COMMIT/src -DDSPERATE_JIT=1 -DDSPERATE_NEON=1 -DDSPERATE_GLES=1
 -DDSPERATE_DSI_FONT_DIR=\"$C/io/dsi_font\" -DDSPERATE_ANALOG_DB_DIR=\"$C/cheat/analog_db\"
 -DDSPERATE_GL_SHADER_DIR=\"$C/gpu/gl/shaders\" -DDSPERATE_VK_DIR=\"$C/gpu/vk\""
export ZIG FLAGS C

cat > obj/one.sh <<'ONE'
set -eu
f=$1
o="obj/$(echo "$f" | tr '/' '_').o"
x=""
case "$f" in
*miniz_tinfl.c) x="-DMINIZ_NO_DEFLATE_APIS -DMINIZ_NO_STDIO -DMINIZ_NO_TIME" ;;
*miniz_tdef.c) x="-DMINIZ_NO_INFLATE_APIS -DMINIZ_NO_STDIO -DMINIZ_NO_TIME" ;;
*miniz.c) x="-DMINIZ_NO_ZLIB_APIS -DMINIZ_NO_STDIO -DMINIZ_NO_TIME" ;;
esac
case "$f" in
*.c) "$ZIG" cc $FLAGS $x -c "$f" -o "$o" ;;
*) "$ZIG" c++ $FLAGS -std=c++17 -c "$f" -o "$o" ;;
esac
ONE
{
	find "DSperate-$COMMIT/src/core" -name '*.cpp' -o -name '*.c' |
		grep -vE '/jit/a32/|/vk_shaders\.cpp$|/gl_lean_stub\.cpp$'
	echo shim/slot_ds.cpp
	echo shim/drawing.cpp
	echo shim/blip_buf/blip_buf.c
} | xargs -P "${JOBS:-4}" -n 1 sh obj/one.sh
echo "{ global: slot_ds_*; local: *; };" > obj/exports
"$ZIG" c++ $TARGET -shared -s -Wl,-z,defs -Wl,--version-script,obj/exports -o out/slot_ds.so obj/*.o -ldl -lpthread
sh "$HERE/build.sh" stamp "$COMMIT" | sed -e '/^image=/d' \
	-e "s/^recipe=.*/recipe=cores\/dsperate\/build-zig.sh, zig $("$ZIG" version)/" > out/slot_ds.so.meta
(cd "$HERE" && sha256sum patches-clang/*.patch) | sed -E 's/^([0-9a-f]+) .(.*)/patch=\2 sha256:\1/' >> out/slot_ds.so.meta
echo "built $WORK/out/slot_ds.so"
