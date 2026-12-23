#!/bin/sh
# Floppy: runs one PC game brought to the console (a port), then gives the screen back to slot.
# Called by launch_frontend.sh with the .port file slot picked, and the mixer's step for slot's
# own volume in SLOT_GAME_FILTER (the note's third line).
#
#   Games/PORTS/<title>.port   one line, the game's id
#   Games/PORTS/<id>/          its files, gptokeyb (the pad as a keyboard) and defaults/
#   Saves/PORTS/<id>/          its settings
#
# The id is only compared with the list below: nothing read from the card is run or used as a
# path. crates/slot-store/src/port.rs holds the same list, and the files each game needs.
SYS="$(cd "$(dirname "$0")/.." && pwd)"
SD="$(dirname "$SYS")"
RUN="${SLOT_RUN:-/run}/slot-port"
PSY="${AGS_PSY:-/sys/class/power_supply/axp2202-battery}"
AMIXER="${AGS_AMIXER:-amixer}"
SYNC="${AGS_SYNC:-sync}"
RMMOD="${AGS_RMMOD:-rmmod}"
POWEROFF="${AGS_POWEROFF:-poweroff}"
SLEEP="${AGS_SLEEP:-sleep}"
LOADER="${AGS_LOADER:-}"
# As slot does (BATTERY_CRITICAL), which is not running to do it. Looked at every ten seconds.
CRITICAL="${AGS_PORT_CRITICAL:-5}"

say() { echo "$(date '+%F %T') port: $*"; }

id=
IFS= read -r id < "$1"
id="$(printf %s "$id" | tr -d '\r')"
case "$id" in
blobbyvolley2) game=blobby.aarch64 keys=blobby.gptk settings=blobby/config.xml ;;
*)
	say "not a game Floppy knows: $1"
	exit 1
	;;
esac
DIR="$SD/Games/PORTS/$id"
SAVES="$SD/Saves/PORTS/$id"
DATA="$RUN/data"
rm -rf "$DATA"
cd "$DIR" && mkdir -p "$SAVES" "$RUN/lib" "$RUN/home" "$DATA/$(dirname "$settings")" || exit 1

# The settings Floppy starts a game with, once: after that they are the player's.
if [ -d defaults ]; then
	(cd defaults && find . -type f) | while IFS= read -r f; do
		[ -e "$SAVES/$f" ] && continue
		mkdir -p "$SAVES/$(dirname "$f")" && cp "defaults/$f" "$SAVES/$f.new" \
			&& mv -f "$SAVES/$f.new" "$SAVES/$f" || say "could not copy $f"
	done
fi

# Saves/ is written to from afar (the web page, another console), and a game looks in its data
# folder before its own files: Blobby Volley 2 would run the Lua it finds there, a replay's rules
# too. That folder is in /run, and the settings alone come from Saves/ and go back to it.
# ALSA loads the libraries ~/.asoundrc names.
export HOME="$RUN/home" XDG_CONFIG_HOME="$RUN/home" XDG_DATA_HOME="$DATA"
if [ -f "$SAVES/$settings" ]; then
	cp "$SAVES/$settings" "$DATA/$settings" || exit 1
fi
keep() {
	[ -s "$DATA/$settings" ] || return 0
	cmp -s "$DATA/$settings" "$SAVES/$settings" && return 0
	mkdir -p "$SAVES/$(dirname "$settings")" && cp "$DATA/$settings" "$SAVES/$settings.new" \
		&& mv -f "$SAVES/$settings.new" "$SAVES/$settings" || say "could not keep the settings"
}
# PPSSPP's SDL alone, through a link: the glibc beside it is not the console's.
ln -sf "$SYS/PPSSPP/lib/libSDL2-2.0.so.0" "$RUN/lib/libSDL2-2.0.so.0" || exit 1
# For the game and gptokeyb alone: the tools this script calls keep the console's libraries.
LIBS="$DIR/libs:$DIR/gl4es:$RUN/lib"
# gl4es: the game's OpenGL 2.1 on the console's OpenGL ES 2, drawn on the framebuffer.
export LIBGL_ES=2 LIBGL_GL=21 LIBGL_FB=2
# The console's buttons, as in psp.sh.
export SDL_GAMECONTROLLERCONFIG="19000000010000000100000000010000,ANBERNIC-keys,platform:Linux,a:b1,b:b0,x:b2,y:b3,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b12,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpleft:h0.8,dpdown:h0.4,dpright:h0.2,leftx:a0,lefty:a1,rightx:a2,righty:a3,lefttrigger:b10,righttrigger:b11,"

# slot plays its own games with the mixer at the top and turns them down itself. What the mixer
# was is kept in /run until it is put back: a script killed half-way does not lose it.
mixer() { $AMIXER -q sset 'digital volume' "$1"; }
quiet() {
	case "${SLOT_GAME_FILTER:-}" in
	"" | *[!0-9]*) return ;;
	esac
	if [ ! -s "$RUN/mixer" ]; then
		$AMIXER sget 'digital volume' | sed -n 's/^ *Mono:[^0-9]*\([0-9][0-9]*\) .*/\1/p' > "$RUN/mixer"
	fi
	[ -s "$RUN/mixer" ] && mixer "$SLOT_GAME_FILTER" || say "could not set the volume"
}
loud() {
	[ -s "$RUN/mixer" ] || return 0
	mixer "$(cat "$RUN/mixer")" && rm -f "$RUN/mixer" || say "could not put the volume back"
}

# The lab, as in psp.sh: with SSH on, WiFi is brought back while the game runs.
lab=
if [ -s "$SD/Config/ssh/authorized_keys" ] && [ -f "$SD/Config/wifi.conf" ] && [ -z "${AGS_NO_LAB:-}" ]; then
	(
		sh "$SYS/slotlink.sh" wifi start "$SD/Config/wifi.conf" > /dev/null 2>&1 \
			&& /sbin/udhcpc -i wlan0 -S -t 5 -T 7 -b -p /run/udhcpc.wlan0.pid > /dev/null 2>&1
	) &
	lab=$!
fi

pad=
played=
guard=
# Asks, then insists: a frozen game does not hold the console.
stop() {
	[ -n "$1" ] && kill "$1" 2> /dev/null || return 0
	for _ in 1 2 3; do
		kill -0 "$1" 2> /dev/null || return 0
		$SLEEP 1
	done
	kill -9 "$1" 2> /dev/null
}
clean() {
	trap - EXIT HUP INT TERM
	[ -n "$guard" ] && kill "$guard" 2> /dev/null
	stop "$played"
	keep
	[ -n "$pad" ] && kill -9 "$pad" 2> /dev/null
	loud
	if [ -n "$lab" ]; then
		kill "$lab" 2> /dev/null
		wait "$lab" 2> /dev/null
		sh "$SYS/slotlink.sh" wifi stop > /dev/null 2>&1
	fi
}
trap 'clean; exit 1' HUP INT TERM
trap clean EXIT

empty() {
	left="$(cat "$PSY/capacity" 2> /dev/null)"
	case "$left" in
	"" | *[!0-9]*) return 1 ;;
	esac
	[ "$left" -le "$CRITICAL" ] || return 1
	case "$(cat "$PSY/status" 2> /dev/null)" in
	Charging | Full) return 1 ;;
	esac
}

# As lid.sh: the WiFi driver goes first, and is not waited for more than five seconds.
power_off() {
	$SYNC
	$RMMOD 8821cs 2> /dev/null &
	rm=$!
	for _ in 1 2 3 4 5; do
		kill -0 "$rm" 2> /dev/null || break
		$SLEEP 1
	done
	$SYNC
	$POWEROFF
	# slot must not start again while the console goes down.
	$SLEEP 10
}

rm -f "$RUN/empty"
quiet
say "$id"
LD_LIBRARY_PATH="$LIBS" $LOADER ./gptokeyb -1 "$game" -c "$DIR/$keys" &
pad=$!
LD_LIBRARY_PATH="$LIBS" $LOADER "./$game" &
played=$!
(
	while $SLEEP 10; do
		empty || continue
		say "battery at $left%: stopping the game"
		: > "$RUN/empty"
		stop "$played"
		break
	done
) &
guard=$!
wait "$played"
code=$?
played=
say "$id ended ($code)"
if [ -e "$RUN/empty" ]; then
	clean
	say "powering off"
	power_off
fi
exit "$code"
