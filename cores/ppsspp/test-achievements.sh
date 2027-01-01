#!/bin/sh
# Runs Floppy's local RetroAchievements answers (floppy/Core/FloppyAchievements.cpp) under PPSSPP's
# own rc_client, on this computer, without PPSSPP, a game or a network:
#
#   cores/ppsspp/test-achievements.sh PPSSPP_SRC [ISO]
#
# PPSSPP_SRC is WORKDIR/ppsspp-src of build-sdl.sh. test-achievements.txt is what slot hands over,
# and the Rust tests hold it to that. With an ISO, prints the hash rcheevos gives it.
# The compiler: $CXX and $CC, else zig as in build-sdl.sh.
set -eu
SRC=$(cd "${1:?usage: $0 PPSSPP_SRC [ISO]}" && pwd)
HERE=$(cd "$(dirname "$0")" && pwd)
if [ -z "${CXX:-}" ]; then
	ZIG=${ZIG:-$(command -v zig || { python3 -c 'import os, ziglang; print(os.path.dirname(ziglang.__file__))' 2> /dev/null \
		|| python -c 'import os, ziglang; print(os.path.dirname(ziglang.__file__))'; } | tr '\\' / | sed 's/\r$//; s/$/\/zig/')}
	CXX="$ZIG c++" CC="$ZIG cc"
fi
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
card=$(cd "$TMP" && { pwd -W 2> /dev/null || pwd; })

cd "$TMP"
mkdir obj
for c in "$SRC"/ext/rcheevos/src/*.c "$SRC"/ext/rcheevos/src/rapi/*.c "$SRC"/ext/rcheevos/src/rcheevos/*.c "$SRC"/ext/rcheevos/src/rhash/*.c; do
	case "$c" in */rc_client_raintegration.c | */rc_libretro.c) continue ;; esac
	echo "$c"
done | xargs -P 4 -n 1 sh -c '$0 -c -w -O1 -DRC_DISABLE_LUA -DRC_CLIENT_SUPPORTS_HASH -I"$1/include" -I"$1/src" -o "obj/$(basename "$2").o" "$2"' "$CC" "$SRC/ext/rcheevos"
$CXX -std=c++17 -Wall -I"$HERE/floppy" -I"$SRC" -o play.exe "$HERE/test-achievements.cpp" "$HERE/floppy/Core/FloppyAchievements.cpp" obj/*.o

play() { # SCENARIO: from a clean card, with the handoff
	rm -rf card
	mkdir card
	sed "s|CARD|$card/card|g" "$HERE/test-achievements.txt" > handoff
	[ "$1" != full ] || mkdir card/psp-unlocks.txt
	FLOPPY_ACHIEVEMENTS="$card/handoff" ./play.exe "$1" "$card/card/psp-unlocks.txt"
	echo "$1: ok"
}
play earn
play full
FLOPPY_ACHIEVEMENTS= FLOPPY_HARDCORE=1 ./play.exe absent
FLOPPY_ACHIEVEMENTS="$card/none" FLOPPY_HARDCORE=1 ./play.exe absent
echo "absent: ok"
[ -z "${2:-}" ] || ./play.exe hash "$2"
