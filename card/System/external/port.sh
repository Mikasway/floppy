#!/bin/sh
# Floppy: runs one PC game brought to the console (a port), then gives the screen back to slot.
# Called by launch_frontend.sh with the .port file slot picked, and the mixer's step for slot's
# own volume in SLOT_GAME_FILTER (the note's third line).
#
#   Games/PORTS/<title>.port   one line, the game's id
#   Games/PORTS/<id>/          its files, gptokeyb (the pad as a keyboard) and defaults/, what its
#                              data folder holds when it starts
#   Saves/PORTS/<id>/          its settings, for a game that does not keep them among its files
#
# The id is only compared with the list below: nothing read from the card is run or used as a
# path. crates/slot-store/src/port.rs holds the same list, and the files each game needs.
SYS="$(cd "$(dirname "$0")/.." && pwd)"
SD="$(dirname "$SYS")"
RUN="${SLOT_RUN:-/run}/slot-port"
PSY="${AGS_PSY:-/sys/class/power_supply/axp2202-battery}"
AMIXER="${AGS_AMIXER:-amixer}"
ASOUND="${AGS_ASOUND:-/etc/asound.conf}"
SYNC="${AGS_SYNC:-sync}"
RMMOD="${AGS_RMMOD:-rmmod}"
POWEROFF="${AGS_POWEROFF:-poweroff}"
SLEEP="${AGS_SLEEP:-sleep}"
LOADER="${AGS_LOADER:-}"
RFKILL="${AGS_RFKILL:-rfkill}"
RFKILL_SYS="${AGS_RFKILL_SYS:-/sys/class/rfkill}"
NET="${AGS_NET_SYS:-/sys/class/net}"
# As slot does (BATTERY_CRITICAL), which is not running to do it. Looked at every ten seconds.
CRITICAL="${AGS_PORT_CRITICAL:-5}"

say() { echo "$(date '+%F %T') port: $*"; }

id=
IFS= read -r id < "$1"
id="$(printf %s "$id" | tr -d '\r')"
# The console's buttons, as in psp.sh.
face="a:b1,b:b0,x:b2,y:b3"
offline=
case "$id" in
blobbyvolley2)
	game=blobby.aarch64 keys=blobby.gptk
	settings="blobby/config.xml blobby/inputconfig.xml"
	;;
PocketMortysTE)
	# Closed, and it looks for an update of itself: it reaches nobody. Its saves are in its own data/.
	offline=1
	game=launch.sh pad_for=ua_host keys=exit-hotkey.ini settings=
	face="a:b0,b:b1,x:b3,y:b2"
	# No multiplayer button, which would have no network. With any NP_CPU but "desempenho", launch.sh
	# becomes the game: told to stop, it does not leave it behind.
	export UA_PM241_MP=0 NP_CPU=normal NP_LOG_PADRAO=1
	;;
*)
	say "not a game Floppy knows: $1"
	exit 1
	;;
esac
DIR="$SD/Games/PORTS/$id"
SAVES="$SD/Saves/PORTS/$id"
DATA="$RUN/data"
# What slot reads once it is back: why the card refused what the game had to keep.
WORD="${SLOT_RUN:-/run}/slot-unsaved"
rm -f "$WORD"
# Settings the card refused wait here for the next start, under the card's own name: they never go
# on another card. In /run: a console turned off loses them.
card="$(head -c 64 "$SD/Config/card-id.txt" 2> /dev/null | tr -d '\r\n')"
case "$card" in
"" | *[!0-9a-f]*) card=none ;;
esac
OWED="$RUN/owed/$card/$id"
cd "$DIR" || exit 1

# Saves/ is written to from afar (the web page, another console), and a game looks in its data
# folder before its own files: Blobby Volley 2 would run the Lua it finds there, a replay's rules
# too. That folder is in /run, made anew from defaults/, and the settings alone come from Saves/
# and go back to it. ALSA loads the libraries ~/.asoundrc names.
export HOME="$RUN/home" XDG_CONFIG_HOME="$RUN/home" XDG_DATA_HOME="$DATA"
# No settings are this big, and /run is small: slot leaves its notes there.
BIG=65536
# owed F: F waits for this card, which still has what F was to replace. Settings put on the card since
# then, by another console or from a kept copy, are the player's last word.
owed() {
	[ -s "$OWED/$1" ] || return 1
	[ -e "$SAVES/$1" ] || [ -e "$OWED/$1.was" ] || return 0
	cmp -s "$SAVES/$1" "$OWED/$1.was" && return 0
	say "$1 changed on the card since it was refused: the card's stays"
	rm -f "$OWED/$1" "$OWED/$1.was"
	return 1
}
fill() {
	rm -rf "$DATA" "$RUN/home"
	mkdir -p "$RUN/lib" "$RUN/home" "$DATA" || return 1
	[ ! -d defaults ] || cp -r defaults/. "$DATA/" || return 1
	for f in $settings; do
		from="$SAVES/$f"
		if owed "$f"; then
			from="$OWED/$f"
			say "$f: the one the card refused last time"
		fi
		[ -d "$from" ] || [ -s "$from" ] || continue
		if [ ! -f "$from" ]; then
			say "$f is not a file: left out"
			continue
		fi
		dd if="$from" of="$DATA/new" bs=$((BIG + 1)) count=1 2> /dev/null || return 1
		if [ "$(wc -c < "$DATA/new")" -gt "$BIG" ]; then
			say "$f is too big: left out"
			rm -f "$DATA/new"
			continue
		fi
		mkdir -p "$DATA/$(dirname "$f")" && mv -f "$DATA/new" "$DATA/$f" || return 1
	done
}
if ! fill; then
	say "no room for the game's settings"
	rm -rf "$DATA"
	exit 1
fi
# The settings the game changed, back on the card. One caught half-written waits for the next time.
# `refused` says why the card did not take them all, and `unkept` which.
keep() {
	refused=
	unkept=
	for f in $settings; do
		[ -s "$DATA/$f" ] || continue
		if ! cmp -s "$DATA/$f" "$SAVES/$f"; then
			if [ -d "$SAVES/$f" ] || [ -d "$SAVES/$f.new" ]; then
				why="a folder is in its place"
			elif why="$({
				export LC_ALL=C
				mkdir -p "$SAVES/$(dirname "$f")" && cp "$DATA/$f" "$SAVES/$f.new" \
					&& cmp "$DATA/$f" "$SAVES/$f.new" && mv -f "$SAVES/$f.new" "$SAVES/$f"
			} 2>&1)"; then
				why=
			else
				why="${why:-the card did not say why}"
				# A piece of it would take the room it lacked.
				rm -f "$SAVES/$f.new"
			fi
			if [ -n "$why" ]; then
				say "could not keep $f: $why"
				# Those Floppy ships are no loss.
				[ -e "$SAVES/$f" ] || ! cmp -s "$DATA/$f" "defaults/$f" || continue
				unkept="$unkept $f"
				case "$why" in
				*"No space left"*) refused=full ;;
				*"Read-only file system"*) refused=read-only ;;
				*) refused=error ;;
				esac
				continue
			fi
		fi
		rm -f "$OWED/$f" "$OWED/$f.was"
	done
}
# Once the game is over: what the card refused waits for the next start, and slot says it.
owe() {
	[ -n "$refused" ] || return 0
	for f in $unkept; do
		mkdir -p "$OWED/$(dirname "$f")" && rm -f "$OWED/$f.was" \
			&& { [ ! -f "$SAVES/$f" ] || cp "$SAVES/$f" "$OWED/$f.was"; } \
			&& mv -f "$DATA/$f" "$OWED/$f" || say "$f is lost"
	done
	rm -f "$WORD"
	echo "$refused" > "$WORD" || say "slot is not told"
}
# PPSSPP's SDL alone, through a link: the glibc beside it is not the console's.
ln -sf "$SYS/PPSSPP/lib/libSDL2-2.0.so.0" "$RUN/lib/libSDL2-2.0.so.0" || exit 1
# For the game and gptokeyb alone: the tools this script calls keep the console's libraries.
LIBS="$DIR/libs:$DIR/gl4es:$RUN/lib"
# gl4es: the game's OpenGL 2.1 on the console's OpenGL ES 2, drawn on the framebuffer.
export LIBGL_ES=2 LIBGL_GL=21 LIBGL_FB=2
export SDL_GAMECONTROLLERCONFIG="19000000010000000100000000010000,ANBERNIC-keys,platform:Linux,$face,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b12,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpleft:h0.8,dpdown:h0.4,dpright:h0.2,leftx:a0,lefty:a1,rightx:a2,righty:a3,lefttrigger:b10,righttrigger:b11,"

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

# BaseOS's sound file sets that step to the top, and holds it there, for as long as a program plays.
# ALSA reads ~/.asoundrc after it, which gives the game the same file without that one entry,
# taken out of a list alone: out of anything else it would leave a file ALSA refuses.
free_mixer() {
	rc="$HOME/.asoundrc"
	rm -f "$rc"
	grep -q 'digital volume' "$ASOUND" 2> /dev/null || return 0
	sed -e ':a' -e '$!{' -e 'N' -e 'ba' -e '}' \
		-e 's/\([[}][[:space:]]*\){[^{}]*digital volume[^{}]*}/\1/g' "$ASOUND" > "$rc" \
		&& [ -s "$rc" ] && ! grep -q 'digital volume' "$rc" && return 0
	rm -f "$rc"
	say "$ASOUND holds the volume: the game plays at its own"
}

# The lab, as in psp.sh: with SSH on, WiFi is brought back while the game runs. Told to stop, it
# stops what brings WiFi up and looks whether it is over, for eight seconds at most: WiFi is not left to
# come up after the game, and what is stuck in the driver, where KILL is not heard, is not waited for.
lab=
if [ -z "$offline" ] && [ -s "$SD/Config/ssh/authorized_keys" ] && [ -f "$SD/Config/wifi.conf" ] && [ -z "${AGS_NO_LAB:-}" ]; then
	(
		read -r me _ < /proc/self/stat
		mine() { grep -q "^PPid:[[:space:]]*$me\$" "/proc/$1/status" 2> /dev/null; }
		since() { cut -d. -f1 /proc/uptime; }
		trap 'p=$!
			mine "$p" && kill "$p" 2> /dev/null
			end=$(($(since) + 8))
			while mine "$p"; do
				[ "$(since)" -lt "$end" ] || {
					kill -9 "$p" 2> /dev/null
					break
				}
				sleep 0.25 2> /dev/null || sleep 1
			done
			exit 1' TERM
		sh "$SYS/slotlink.sh" wifi start "$SD/Config/wifi.conf" > /dev/null 2>&1 &
		if wait "$!"; then
			"${AGS_UDHCPC:-/sbin/udhcpc}" -i wlan0 -S -t 5 -T 7 -b -p /run/udhcpc.wlan0.pid > /dev/null 2>&1 &
			wait "$!"
		fi
	) &
	lab=$!
fi

# An offline game: the radio is off before it starts, and nothing here turns it on. `radio` says it is to
# be put back; slot, which brings WiFi up again on the shelf, does so too if this script is killed.
radio=
blocked() {
	for r in "$RFKILL_SYS"/*; do
		[ "$(cat "$r/type" 2> /dev/null)" = wlan ] && [ "$(cat "$r/soft" 2> /dev/null)" = 1 ] && return 0
	done
	return 1
}
# WiFi, or a network cable on USB.
networked() { grep -qx up "$NET"/*/operstate 2> /dev/null; }
silence() {
	blocked || radio=1
	sh "$SYS/slotlink.sh" wifi off > /dev/null 2>&1
	for _ in 1 2 3 4 5; do
		networked || return 0
		$SLEEP 1
	done
	return 1
}

pad=
vol=
played=
guard=
# One that ended was waited for along with the rest: its number may be another's by now.
ours() { [ -n "$1" ] && grep -q "^PPid:[[:space:]]*$$\$" "/proc/$1/status" 2> /dev/null; }
# Asks, then insists: a frozen game does not hold the console.
stop() {
	ours "$1" && kill "$1" 2> /dev/null || return 0
	for _ in 1 2 3; do
		ours "$1" || return 0
		$SLEEP 1
	done
	ours "$1" && kill -9 "$1" 2> /dev/null
}
# The volume keys, before the mixer is put back: slot may still write the level to the card, which
# it has three seconds for.
deaf() {
	ours "$vol" || return 0
	kill "$vol" 2> /dev/null
	(
		$SLEEP 3
		ours "$vol" && kill -9 "$vol" 2> /dev/null
	) &
	late=$!
	wait "$vol" 2> /dev/null
	ours "$late" && kill -9 "$late" 2> /dev/null
	vol=
}
clean() {
	trap - EXIT
	trap '' HUP INT TERM
	ours "$guard" && kill "$guard" 2> /dev/null
	keep
	stop "$played"
	keep
	owe
	ours "$pad" && kill -9 "$pad" 2> /dev/null
	deaf
	loud
	if [ -n "$lab" ]; then
		ours "$lab" && kill "$lab" 2> /dev/null
		wait "$lab" 2> /dev/null
		sh "$SYS/slotlink.sh" wifi stop > /dev/null 2>&1
	fi
	[ -z "$radio" ] || $RFKILL unblock wifi || say "could not put the radio back"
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
if [ -n "$offline" ] && ! silence; then
	say "$id: the network is still up, it does not start"
	exit 1
fi
free_mixer
quiet
say "$id"
LD_LIBRARY_PATH="$LIBS" $LOADER ./gptokeyb -1 "${pad_for:-$game}" -c "$DIR/$keys" &
pad=$!
LD_LIBRARY_PATH="$LIBS" $LOADER "./$game" &
played=$!
# Vol+ and Vol-: slot, stopped, does not answer them, so its binary listens beside the game. Only
# one that says it can: an older slot would put the shelf over the game. Not with a mixer nobody
# would put back.
if [ -s "$RUN/mixer" ] && grep -qF 'slot: port volume keys' "$SYS/slot" 2> /dev/null; then
	(
		export SLOT_ROOT="$SD" AGS_AMIXER="$AMIXER"
		exec "${AGS_LOADER:-/lib/ld-linux-aarch64.so.1}" "$SYS/slot" --port-volume
	) &
	vol=$!
fi
(
	told=
	while $SLEEP 10; do
		# The lid and a held power button turn the console off without a word to this script.
		# What the card refuses is said when it starts, not every ten seconds.
		keep > "$RUN/kept" 2>&1
		[ "$refused" = "$told" ] || cat "$RUN/kept"
		told="$refused"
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
