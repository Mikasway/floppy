#!/bin/sh
# Builds a Floppy release for the H700 handhelds:
#
#   PPSSPP_SDL=DIR tools/make-release.sh VERSION [BASE]
#
# VERSION   x.y.z, newer than the last release (the console compares them as numbers).
# BASE      a folder or a zip holding what Floppy ships besides its own binary: the
#           console cores in System/, BIOS/PPSSPP... Default: the latest
#           release on GitHub, downloaded.
# PPSSPP_SDL  (required) a folder holding Floppy's own PPSSPPSDL and its assets-1.20.4/,
#           as cores/ppsspp/build-sdl.sh makes them in WORKDIR/out: they replace the base's in
#           System/PPSSPP. The base's older System/PPSSPP/assets/ stays.
#
# The official slot v1.16.0 release gives every file of slot's own (mGBA, gpSP, Gambatte, the
# web server...): an update replaces System/ with the zip's, so the zip must hold all of it.
# Writes target-release/floppy-vVERSION-h700.zip and target-release/versions.json.
# To publish them, push a branch release-vVERSION holding those two files and a
# release-notes.md: .github/workflows/publish-release.yml makes the release vVERSION on main
# from them and deletes the branch.
#
# Needs Bun (web UI), cargo-zigbuild, Python 3, Zig, aarch64-linux-gnu-strip,
# git, cmake, ninja and patch (TIC-80's and the Dreamcast's cores), curl, unzip, zip and sha256sum.
set -eu

VERSION="${1:?usage: $0 VERSION [BASE]}"
BASE="${2:-}"
case "$VERSION" in
*[!0-9.]* | *..* | .* | *.) echo "VERSION must be x.y.z" >&2; exit 1 ;;
esac
REPO="Mikasway/floppy"
OFFICIAL="https://github.com/slot-cfw/slot/releases/download/v1.16.0/slot-v1.16.0-h700.zip"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PPSSPP_SDL="${PPSSPP_SDL:-}"
if [ ! -f "$PPSSPP_SDL/PPSSPPSDL" ] || [ ! -d "$PPSSPP_SDL/assets-1.20.4" ]; then
	echo "PPSSPP_SDL must be a folder holding PPSSPPSDL and assets-1.20.4/ (cores/ppsspp/build-sdl.sh makes them)" >&2
	exit 1
fi
PPSSPP_SDL="$(cd "$PPSSPP_SDL" && pwd)"
if grep -q deeplayer "$PPSSPP_SDL/PPSSPPSDL"; then
	echo "$PPSSPP_SDL/PPSSPPSDL is Anbernic's PPSSPP, not Floppy's build (cores/ppsspp/build-sdl.sh)" >&2
	exit 1
fi
OUT="$ROOT/target-release"
rm -rf "$OUT"
mkdir -p "$OUT/unpack"

NAME="floppy-v$VERSION"
TREE="$OUT/$NAME"

echo "official slot v1.16.0"
curl -fsSL -o "$OUT/official.zip" "$OFFICIAL"
unzip -q "$OUT/official.zip" -d "$OUT/unpack/official"
mv "$OUT/unpack/official/slot-v1.16.0" "$TREE"

if [ -z "$BASE" ]; then
	echo "base: the latest Floppy release"
	curl -fsSL -o "$OUT/latest.json" "https://github.com/$REPO/releases/latest/download/versions.json" || {
		echo "No release available. Supply a local base folder or zip as argument 2." >&2
		exit 1
	}
	tag="$(sed -n 's/.*"tag": *"\([^"]*\)".*/\1/p' "$OUT/latest.json")"
	zip="$(sed -n 's/.*"zip": *"\([^"]*\)".*/\1/p' "$OUT/latest.json")"
	curl -fsSL -o "$OUT/base.zip" "https://github.com/$REPO/releases/download/$tag/$zip"
	BASE="$OUT/base.zip"
fi
if [ -f "$BASE" ]; then
	unzip -q "$BASE" -d "$OUT/unpack/base"
	BASE="$(find "$OUT/unpack/base" -mindepth 1 -maxdepth 1 -type d | head -1)"
fi
echo "base: $BASE"
cp -R "$BASE/." "$TREE/"
# The base's own slot and patch are replaced below.
rm -f "$TREE/System/slot" "$TREE/System/licenses/slot-enhanced-vs-v1.16.0.patch" \
	"$TREE/System/licenses/floppy-vs-slot-v1.16.0.patch"

echo "card files"
cp -R "$ROOT/card/System/." "$TREE/System/"
cp "$ROOT/licenses/"*.txt "$TREE/System/licenses/"
python3 "$ROOT/tools/build-geolith.py" --work "$OUT/unpack/geolith" \
	--output "$TREE/System/geolith_libretro.so"
# The Dreamcast's core, Nodosumi, built here for the H700 with Floppy's patches, with its source
# (GPL-3.0).
rm -f "$TREE/System/licenses/"nodosumi-*.tar.gz
"$ROOT/cores/nodosumi/build.sh" "$OUT/unpack/nodosumi"
cp "$OUT/unpack/nodosumi/out/nodosumi_libretro.so" "$TREE/System/"
cp "$OUT/unpack/nodosumi/out/nodosumi_libretro.so.meta" "$OUT/unpack/nodosumi/out/"nodosumi-*.tar.gz \
	"$TREE/System/licenses/"
tar -czf "$TREE/System/licenses/nodosumi-patches.tar.gz" -C "$ROOT/cores/nodosumi" patches build.sh
# The Nintendo DS's core, DSperate, built here for the H700, with its source (GPL-3.0). melonDS,
# the DS's other core, comes from BASE.
rm -f "$TREE/System/licenses/"dsperate-*
"$ROOT/cores/dsperate/build-zig.sh" "$OUT/unpack/dsperate"
cp "$OUT/unpack/dsperate/out/slot_ds.so" "$TREE/System/slot_ds.so"
cp "$OUT/unpack/dsperate/out/slot_ds.so.meta" "$OUT/unpack/dsperate/out/"dsperate-*.tar.gz \
	"$ROOT/licenses/dsperate-GPL-3.0.txt" "$TREE/System/licenses/"
tar -czf "$TREE/System/licenses/dsperate-shim.tar.gz" -C "$ROOT/cores/dsperate" \
	shim patches patches-clang build.sh build-zig.sh
# TIC-80's core, built here for the H700, with its source (MIT, and LGPL-2.1 for blip-buf).
rm -f "$TREE/System/licenses/"tic80-*
"$ROOT/cores/tic80/build.sh" "$OUT/unpack/tic80"
cp "$OUT/unpack/tic80/out/tic80_libretro.so" "$TREE/System/"
cp "$OUT/unpack/tic80/out/tic80_libretro.so.meta" "$OUT/unpack/tic80/out/"tic80-*.tar.gz \
	"$ROOT/cores/tic80/build.sh" "$ROOT/licenses/tic80.txt" "$TREE/System/licenses/"
mv "$TREE/System/licenses/build.sh" "$TREE/System/licenses/tic80-build.sh"
# Floppy's own PPSSPPSDL and its assets, over the base's.
mkdir -p "$TREE/System/PPSSPP"
rm -rf "$TREE/System/PPSSPP/assets-1.20.4"
cp "$PPSSPP_SDL/PPSSPPSDL" "$TREE/System/PPSSPP/PPSSPPSDL"
cp -R "$PPSSPP_SDL/assets-1.20.4" "$TREE/System/PPSSPP/assets-1.20.4"
sha="$(sha256sum "$TREE/System/PPSSPP/PPSSPPSDL")" || exit 1
echo "PPSSPPSDL sha256 (for the release notes): ${sha%% *}"
# The French readme at the root of the zip is the repo's, not the base's.
cp "$ROOT/card/LISEZMOI.txt" "$TREE/LISEZMOI.txt"

echo "Floppy web"
(cd "$ROOT/web" && bun install --frozen-lockfile && bun run build)
rm -rf "$TREE/System/web"
mkdir -p "$TREE/System/web"
cp -R "$ROOT/web/dist/." "$TREE/System/web/"

echo "Floppy $VERSION"
cd "$ROOT"
SLOT_VERSION="$VERSION" cargo zigbuild --profile device --target aarch64-unknown-linux-gnu.2.31 \
	-p slot --no-default-features --features device,nds
aarch64-linux-gnu-strip --strip-debug -o "$TREE/System/slot" \
	target/aarch64-unknown-linux-gnu/device/slot
git diff 8fbc6084ece5bc9b4b18a0fb6ef423df21606f49..HEAD -- . ':(exclude)card/System/*-labels.txt' \
	> "$TREE/System/licenses/floppy-vs-slot-v1.16.0.patch"

# Every core comes from BASE except geolith, nodosumi, slot_ds and tic80 (above). Until a release holds
# them, put nestopia_libretro.so and melonds_libretro.so in BASE's System/ by hand: the libretro
# buildbot's https://buildbot.libretro.com/nightly/linux/aarch64/latest/nestopia_libretro.so.zip,
# unzipped, and a melonDS that loads on the console's glibc.
for need in slot launch_frontend.sh mgba_libretro.so gpsp_libretro.so gambatte_libretro.so \
	fceumm_libretro.so nestopia_libretro.so snes9x2005_plus_libretro.so snes9x_libretro.so pcsx_rearmed_libretro.so \
	genesis_plus_gx_libretro.so geolith_libretro.so nodosumi_libretro.so tic80_libretro.so slot_ds.so melonds_libretro.so dc-disc-labels.txt psp-umd-labels.txt md-cart-labels.txt sms-cart-labels.txt \
	gg-cart-labels.txt famicom-cart-labels.txt dev/dropbearmulti dev/ssh.sh \
	PPSSPP/PPSSPPSDL PPSSPP/assets-1.20.4/ui_images/buttons.svg; do
	[ -f "$TREE/System/$need" ] || { echo "missing System/$need" >&2; exit 1; }
done

ZIP="$NAME-h700.zip"
(cd "$OUT" && zip -qr -X "$ZIP" "$NAME")
SIZE="$(wc -c < "$OUT/$ZIP" | tr -d ' ')"
SHA="$(sha256sum "$OUT/$ZIP" | cut -d' ' -f1)"
printf '{"version": "%s", "tag": "v%s", "zip": "%s", "size": %s, "sha256": "%s", "floppy": true}\n' \
	"$VERSION" "$VERSION" "$ZIP" "$SIZE" "$SHA" > "$OUT/versions.json"
rm -rf "$OUT/unpack" "$OUT/official.zip" "$OUT/base.zip" "$OUT/latest.json"
echo "built $OUT/$ZIP ($SIZE bytes) and $OUT/versions.json"
