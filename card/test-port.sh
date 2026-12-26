#!/bin/sh
set -eu

# port.sh reaches PPSSPP's SDL through a symbolic link: see test-psp.sh for MSYS.
MSYS=winsymlinks:nativestrict
export MSYS

HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
# A disk that is frozen, for thirty seconds: what writes to it is stuck in the kernel, as with a driver
# that hangs, and does not even hear KILL. Only root on Linux can.
freeze() {
	mkdir -p "$TMP/disk"
	{
		truncate -s 8M "$TMP/disk.img" && mkfs.ext4 -q "$TMP/disk.img" \
			&& mount -o loop "$TMP/disk.img" "$TMP/disk" && fsfreeze -f "$TMP/disk"
	} > /dev/null 2>&1 || return 1
	(sleep 30; fsfreeze -u "$TMP/disk") > /dev/null 2>&1 &
	thawer=$!
}
thaw() {
	[ -d "$TMP/disk" ] || return 0
	[ -z "${thawer:-}" ] || kill "$thawer" 2> /dev/null || true
	thawer=
	fsfreeze -u "$TMP/disk" 2> /dev/null || true
	# What was stuck may take a moment to let go of it.
	n=0
	while grep -q " $TMP/disk " /proc/mounts && [ "$n" -lt 100 ]; do
		umount "$TMP/disk" 2> /dev/null || sleep 0.1
		n=$((n + 1))
	done
	rm -rf "$TMP/disk" "$TMP/disk.img"
}

trap 'thaw; rm -rf "$TMP"' EXIT HUP INT TERM
CARD="$TMP/card"
GAME="$CARD/Games/PORTS/blobbyvolley2"
PORT="$CARD/Games/PORTS/Blobby Volley 2.port"
SAVES="$CARD/Saves/PORTS/blobbyvolley2"

fail() {
	echo "port: $*" >&2
	[ ! -f "$TMP/out.log" ] || cat "$TMP/out.log" >&2
	exit 1
}

# BaseOS's own /etc/asound.conf (1.6.1 and 1.7.2), to the letter: it holds the mixer at the top for
# as long as a game plays.
baseos_sound() {
	cat <<'EOF'
pcm.!default {
	type hooks
	slave.pcm "hw:audiocodec"
	hooks.0 {
	type ctl_elems
	hook_args [
		{
			name "LINEOUT Switch"
			preserve true
			lock true
			value 1
		}
		{
			name "SPK Switch"
			preserve true
			lock true
			value 1
		}
		{
			name "OutputL Mixer DACL Switch"
			preserve true
			lock true
			value 1
		}
		{
            name "OutputR Mixer DACR Switch"
            preserve true
			lock true
            value 1
        }
		{
            name "digital volume"
            preserve true
			lock true
            value 63
        }
	]
	}
}

pcm.playback_hp {
	type hooks
	slave.pcm "hw:audiocodec"
	hooks.0 {
	type ctl_elems
	hook_args [
		{
            name "LINEOUT Switch"
            preserve true
			lock true
            value 1
        }
		{
            name "OutputL Mixer DACL Switch"
            preserve true
			lock true
            value 1
        }
		{
            name "OutputR Mixer DACR Switch"
            preserve true
			lock true
            value 1
        }
		{
            name "digital volume"
            preserve true
			lock true
            value 63
        }
	]
	}
}

pcm.playback_hdmi {
	type hw
	card ahubhdmi
}
EOF
}

# A card with a stand-in game and gptokeyb, a mixer that remembers its step, and a battery.
setup() {
	rm -rf "$CARD" "$TMP/run" "$TMP/bat" "$TMP/calls" "$TMP/slot.pid" "$TMP/kept" "$TMP/lock"
	mkdir -p "$CARD/System/external" "$CARD/System/PPSSPP/lib" "$GAME/defaults/blobby" "$TMP/run" "$TMP/bat" "$TMP/bin"
	cp "$HERE/System/external/port.sh" "$CARD/System/external/"
	echo sdl > "$CARD/System/PPSSPP/lib/libSDL2-2.0.so.0"
	echo "blobbyvolley2" > "$PORT"
	echo shipped > "$GAME/defaults/blobby/config.xml"
	echo 100 > "$TMP/bat/capacity"
	echo Discharging > "$TMP/bat/status"
	echo 63 > "$TMP/mixer"
	baseos_sound > "$TMP/asound.conf"
	: > "$TMP/calls"
	cat > "$TMP/bin/amixer" <<EOF
#!/bin/sh
[ -z "\${LD_LIBRARY_PATH:-}" ] || echo amixer >> "$TMP/leak"
case "\$1" in
sget) printf "Simple mixer control 'digital volume',0\n  Limits: 0 - 63\n  Mono: %s [87%%]\n" "\$(cat "$TMP/mixer")" ;;
-q)
	if [ -s "$TMP/lock" ] && kill -0 "\$(cat "$TMP/lock")" 2> /dev/null; then
		echo "amixer: Invalid command!" >&2
		exit 1
	fi
	echo "\$4" > "$TMP/mixer"
	;;
esac
EOF
	for name in sync rmmod poweroff; do
		printf '#!/bin/sh\necho "%s $*" >> "%s"\n' "$name" "$TMP/calls" > "$TMP/bin/$name"
	done
	# Ten seconds of the battery's watch go by in one.
	printf '#!/bin/sh\nexec sleep 1\n' > "$TMP/bin/sleep1"
	printf 'echo $$ > "%s"\necho "$@" > "%s"\nexec sleep 60\n' "$TMP/pad.pid" "$TMP/pad.args" > "$GAME/gptokeyb"
	keys
	game 'exit 0'
	chmod +x "$TMP/bin/"*
}

# slot's binary, listening to the volume keys: told to stop it still moves the mixer, then takes
# its time to write the level to the card.
keys() {
	[ $# -gt 0 ] || set -- "trap '\"\$AGS_AMIXER\" -q sset \"digital volume\" 20; sleep 0.3; echo \"\$SLOT_ROOT\" > \"$TMP/kept\"; exit 0' TERM"
	cat > "$CARD/System/slot" <<EOF
# slot: port volume keys
[ -z "\${LD_LIBRARY_PATH:-}" ] || echo slot >> "$TMP/leak"
$1
echo \$\$ > "$TMP/slot.pid"
echo "\$@" > "$TMP/slot.args"
while :; do sleep 0.1; done
EOF
}

# It opens the sound as ALSA does: ~/.asoundrc has the last word on the console's own file, and a
# mixer step named there is set, and held until the game ends.
game() {
	cat > "$GAME/blobby.aarch64" <<EOF
conf="\$HOME/.asoundrc"
[ -f "\$conf" ] || conf="$TMP/asound.conf"
if grep -q "digital volume" "\$conf" 2> /dev/null; then
	echo 63 > "$TMP/mixer"
	echo \$\$ > "$TMP/lock"
fi
cat "$TMP/mixer" > "$TMP/heard"
cat "\$XDG_DATA_HOME/blobby/config.xml" > "$TMP/read"
echo \$PPID > "$TMP/port.pid"
echo \$\$ > "$TMP/game.pid"
cat "$TMP/run/slot-port/lib/libSDL2-2.0.so.0" > "$TMP/sdl"
echo "\$LD_LIBRARY_PATH" > "$TMP/path"
echo mine > "\$XDG_DATA_HOME/blobby/config.xml"
echo "\$HOME \$XDG_CONFIG_HOME" > "$TMP/home"
$1
EOF
}

play() {
	SLOT_RUN="$TMP/run" AGS_PSY="$TMP/bat" AGS_AMIXER="$TMP/bin/amixer" AGS_SYNC="$TMP/bin/sync" \
		AGS_RMMOD="$TMP/bin/rmmod" AGS_POWEROFF="$TMP/bin/poweroff" AGS_SLEEP="$TMP/bin/sleep1" AGS_LOADER=sh \
		AGS_NO_LAB="${LAB-1}" AGS_ASOUND="$TMP/asound.conf" SLOT_GAME_FILTER="${VOLUME-55}" sh "$CARD/System/external/port.sh" "$PORT" > "$TMP/out.log" 2>&1
}

mixer_is() { [ "$(cat "$TMP/mixer")" = "$1" ] || fail "$2: the mixer is at $(cat "$TMP/mixer")"; }
pad_gone() {
	! kill -0 "$(cat "$TMP/pad.pid")" 2> /dev/null || fail "$1: gptokeyb still runs"
	[ ! -s "$TMP/slot.pid" ] || ! kill -0 "$(cat "$TMP/slot.pid")" 2> /dev/null || fail "$1: slot still listens"
}

game_gone() { ! kill -0 "$(cat "$TMP/game.pid")" 2> /dev/null || fail "$1: the game still runs"; }

setup
play || fail "a game that ends well did not"
[ "$(cat "$TMP/heard")" = 55 ] || fail "the game did not play at Floppy's volume"
mixer_is 63 "after the game"
[ ! -e "$TMP/run/slot-port/mixer" ] || fail "the mixer's step was kept after it was put back"
pad_gone "after the game"
grep -q -- "-1 blobby.aarch64 -c .*/blobby.gptk" "$TMP/pad.args" || fail "gptokeyb was not told what to do"
[ "$(cat "$TMP/read")" = shipped ] || fail "the game did not find the settings Floppy ships"
[ "$(cat "$TMP/sdl")" = sdl ] || fail "the game does not reach PPSSPP's SDL"
[ ! -e "$TMP/leak" ] || fail "the game's libraries are in the way of the console's own tools"
grep -q "Saves" "$TMP/home" && fail "a file sent to Saves would pass for a system setting"
grep -q "gl4es" "$TMP/path" || fail "the game was not given its libraries"
grep -q "PPSSPP" "$TMP/path" && fail "PPSSPP's own glibc is in the game's way"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "the settings did not land in Saves/PORTS"
play || fail "the second game"
[ "$(cat "$TMP/read")" = mine ] || fail "the player's settings were written over"

# The mixer answers while the game plays, and all the rest of BaseOS's sound is as it was.
RC="$TMP/run/slot-port/home/.asoundrc"
squeeze() { tr -d ' \t\n' < "$1"; }
setup
game "LD_LIBRARY_PATH= \"$TMP/bin/amixer\" -q sset 'digital volume' 30 && cp \"$TMP/mixer\" \"$TMP/heard\""
play || fail "the mixer is held while the game plays"
[ "$(cat "$TMP/heard")" = 30 ] || fail "the volume did not move during the game"
mixer_is 63 "after a game whose volume moved"
awk '/^[ \t]*\{$/ { block = $0; next } block { block = block $0; if (/\}/) { if (block !~ /digital volume/) print block; block = "" } next } 1' \
	"$TMP/asound.conf" > "$TMP/expected"
[ "$(squeeze "$RC")" = "$(squeeze "$TMP/expected")" ] || fail "BaseOS's sound was changed: $(cat "$RC")"
[ "$(grep -c Switch "$RC")" = 7 ] || fail "a switch of the sound chip was lost"

# The same on one line.
setup
echo 'pcm.!default { type hooks slave.pcm "hw:0" hooks.0 { type ctl_elems hook_args [ { name "SPK Switch" value 1 } { name "digital volume" lock true value 63 } ] } }' > "$TMP/asound.conf"
play || fail "a game with the sound on one line"
[ "$(cat "$TMP/heard")" = 55 ] || fail "the volume is held by a file on one line"
[ "$(squeeze "$RC")" = 'pcm.!default{typehooksslave.pcm"hw:0"hooks.0{typectl_elemshook_args[{name"SPKSwitch"value1}]}}' ] \
	|| fail "the sound on one line was changed: $(cat "$RC")"

# One it cannot take the volume out of is left alone, out loud, and the game still runs.
# Without its block, a named entry would leave its name behind, and ALSA refuse the whole file.
for shape in 'pcm.!default.hooks.0.hook_args.0.name "digital volume"' \
	'pcm.!default { hooks.0 { hook_args { 0 { name "SPK Switch" value 1 } 1 { name "digital volume" value 63 } } } }'; do
	echo "$shape" > "$TMP/asound.conf"
	play || fail "a sound file of another shape kept the game out"
	[ ! -e "$RC" ] || fail "a sound file of another shape was used: $(cat "$RC")"
	grep -q "holds the volume" "$TMP/out.log" || fail "the volume is held in silence"
	mixer_is 63 "after a sound file of another shape"
done

# Nothing holds the volume, or there is no such file: ALSA is left as it is, and what an earlier
# game left there is gone.
for sound in 'pcm.!default { type hw card 0 }' ""; do
	setup
	mkdir -p "$TMP/run/slot-port/home"
	echo stale > "$RC"
	if [ -n "$sound" ]; then echo "$sound" > "$TMP/asound.conf"; else rm "$TMP/asound.conf"; fi
	play || fail "a game with '$sound' for the sound"
	[ ! -e "$RC" ] || fail "a sound file was made out of '$sound'"
	[ "$(cat "$TMP/heard")" = 55 ] || fail "the game did not play at Floppy's volume with '$sound'"
	grep -q "holds the volume" "$TMP/out.log" && fail "'$sound' was said to hold the volume"
done

# The volume keys: slot listens as long as the game, and the level is on the card when it is back.
setup
listening='n=0
until [ -s "'"$TMP"'/slot.pid" ] || [ "$n" -ge 50 ]; do n=$((n + 1)); sleep 0.1; done'
game "$listening"
play || fail "a game with the volume keys"
[ "$(cat "$TMP/slot.args" 2> /dev/null)" = --port-volume ] || fail "nobody listens to the volume keys"
[ "$(cat "$TMP/kept" 2> /dev/null)" = "$CARD" ] || fail "back before the level was on the card"
[ ! -e "$TMP/leak" ] || fail "the game's libraries were given to slot"
mixer_is 63 "after a game with the volume keys"
pad_gone "after a game with the volume keys"

# One that will not stop does not hold the console, and one that falls does not stop the game.
setup
keys 'trap "" TERM'
game "$listening"
play || fail "a game whose volume keys froze"
mixer_is 63 "after the volume keys froze"
pad_gone "after the volume keys froze"
setup
keys 'exit 1'
play || fail "the volume keys took the game with them"
mixer_is 63 "after the volume keys fell"

# One that fell while the game ran left its number to another program, which is not to be stopped.
# Only root on Linux can choose the next number: elsewhere there is nothing to see.
heir='n=0
until [ -s "'"$TMP"'/fell" ] || [ "$n" -ge 50 ]; do n=$((n + 1)); sleep 0.1; done
fell=$(cat "'"$TMP"'/fell"); next=/proc/sys/kernel/ns_last_pid
[ -w "$next" ] || exit 0
for _ in 1 2 3 4 5 6 7 8 9 10; do
	sleep 0.1
	echo $((fell - 1)) > "$next"
	sleep 30 &
	[ "$!" != "$fell" ] || { echo "$!" > "'"$TMP"'/heir"; exit 0; }
	kill "$!"
done'
# SSH is on, and the lab ends at once: what brings WiFi back leaves the number of its caller.
lab() {
	LAB=
	mkdir -p "$CARD/Config/ssh"
	echo key > "$CARD/Config/ssh/authorized_keys"
	: > "$CARD/Config/wifi.conf"
	cat > "$CARD/System/slotlink.sh" <<EOF
echo "\$1 \$2" >> "$TMP/calls"
[ "\$2" != start ] || echo \$PPID > "$TMP/fell"
exit 1
EOF
}
for who in "the volume keys" gptokeyb "the lab"; do
	setup
	rm -f "$TMP/fell" "$TMP/heir"
	fall="echo \$\$ > \"$TMP/fell\"; exit 1"
	case "$who" in
	gptokeyb) echo "$fall" > "$GAME/gptokeyb" ;;
	"the lab") lab ;;
	*) keys "$fall" ;;
	esac
	game "$heir"
	play || fail "a game that lost $who"
	unset LAB
	[ "$who" != "the lab" ] || grep -qx "wifi stop" "$TMP/calls" || fail "the lab's WiFi was left on"
	if [ -s "$TMP/heir" ]; then
		kill "$(cat "$TMP/heir")" 2> /dev/null || fail "another program was stopped for $who"
	else
		echo "port: not checked here, it takes root on Linux: the number $who left to another program"
	fi
done

# The game ends once this script was told to stop, by itself while the settings go to the card or
# later on being told: its number may be another program's before the script looks at it again. What
# compares the settings, or what the script sleeps with, ends the game and has its number taken.
mkdir -p "$TMP/slow"
for when in "by itself" "when told"; do
	setup
	rm -f "$TMP/port.pid" "$TMP/game.pid" "$TMP/pad.args" "$TMP/fell" "$TMP/heir" "$TMP/slow/"*
	case "$when" in
	"by itself")
		game 'exec sleep 60'
		tool="$TMP/slow/cmp" end='kill -9 "$(cat "$TMP/fell")"' real="$(command -v cmp)"
		;;
	*)
		game "trap : TERM; until [ -e \"$TMP/slow/end\" ]; do sleep 0.1; done"
		tool="$TMP/bin/sleep1" end=': > "$TMP/slow/end"' real="sleep 1 #"
		;;
	esac
	cat > "$tool" <<EOF
#!/bin/sh
TMP="$TMP"
if [ "\$PPID" = "\$(cat "$TMP/port.pid")" ] && [ ! -e "$TMP/fell" ]; then
	cp "$TMP/game.pid" "$TMP/fell"
	$end
	(
$heir
	)
fi
exec $real "\$@"
EOF
	chmod +x "$tool"
	(
		PATH="$TMP/slow:$PATH"
		play
	) &
	shell=$!
	n=0
	until [ -s "$TMP/port.pid" ] && [ -s "$TMP/game.pid" ] && [ -s "$TMP/pad.args" ]; do
		n=$((n + 1))
		[ "$n" -lt 100 ] || fail "the game to end $when never started"
		sleep 0.1
	done
	sleep 0.5
	kill "$(cat "$TMP/port.pid")"
	wait "$shell" && fail "an interrupted game that ended $when passed for one that ended well"
	[ -s "$TMP/fell" ] || fail "the game did not end $when"
	if [ -s "$TMP/heir" ]; then
		kill "$(cat "$TMP/heir")" 2> /dev/null || fail "another program was stopped for the game that ended $when"
	else
		echo "port: not checked here, it takes root on Linux: the number a game that ended $when left to another program"
	fi
done

# A sleep that takes whole seconds only, as some have: what is counted in rounds lasts four times more.
whole_sleep() {
	mkdir -p "$TMP/whole"
	printf '#!/bin/sh\n[ "$1" != 0.25 ] || exit 1\nexec %s "$@"\n' "$(command -v sleep)" > "$TMP/whole/sleep"
	chmod +x "$TMP/whole/sleep"
}

# For what brings WiFi up: waits until the lab was told to stop. It is gone then, or what it had started
# is, or it has more to do than wait for that.
told="up=\$PPID; lab=\$(sed -n 's/^PPid:[[:space:]]*//p' /proc/\$up/status); n=0
while kill -0 \"\$up\" 2> /dev/null && kill -0 \"\$lab\" 2> /dev/null \\
	&& [ \"\$(grep -l \"^PPid:[[:space:]]*\$lab\\\$\" /proc/[0-9]*/status 2> /dev/null | wc -l)\" -lt 2 ]; do
	n=\$((n + 1)); [ \"\$n\" -lt 300 ] || exit 1; sleep 0.1
done"

# With SSH on, a game may end while WiFi is on its way: it is not left to come up beside slot.
radio() {
	lab
	rm -rf "$TMP/radio" "$TMP/game.pid"
	mkdir -p "$TMP/radio/net" "$TMP/radio/ctrl" "$TMP/radio/run"
	cp "$HERE/System/slotlink.sh" "$CARD/System/"
	# It is at work until a second after the lab was told to stop, however long that took.
	supplicant "$told
sleep 1
: > \"$TMP/radio/up\"
: > \"$TMP/radio/ctrl/wlan0\"
: > \"$TMP/radio/joined\""
	cat > "$TMP/radio/cli" <<EOF
#!/bin/sh
[ "\$5" != ping ] || echo PONG
[ "\$5" = terminate ] || exit 0
[ -e "$TMP/radio/ctrl/wlan0" ] && rm -f "$TMP/radio/ctrl/wlan0" "$TMP/radio/up"
EOF
	chmod +x "$TMP/radio/cli"
	export AGS_NET_SYS="$TMP/radio/net" AGS_RUN="$TMP/radio/run" AGS_CTRL_DIR="$TMP/radio/ctrl" AGS_UDHCPC=true \
		AGS_WPA_SUPPLICANT="$TMP/radio/supplicant" AGS_WPA_CLI="$TMP/radio/cli" AGS_IP=true AGS_RFKILL=true
}
supplicant() {
	printf '#!/bin/sh\n: > "%s"\n%s\n' "$TMP/radio/asked" "$1" > "$TMP/radio/supplicant"
	chmod +x "$TMP/radio/supplicant"
}
# Waits for a file, ten seconds at most.
come='n=0; until [ -e "$file" ] || [ "$n" -ge 100 ]; do n=$((n + 1)); sleep 0.1; done'
setup
radio
game 'sleep 1'
play || fail "a game that ended before wlan0 was there"
# The console's WiFi shows up once the game is over: nothing is left waiting for it.
mkdir "$TMP/radio/net/wlan0"
sleep 3
[ ! -e "$TMP/radio/asked" ] || fail "WiFi came up after a game that ended before wlan0 was there"
setup
radio
mkdir "$TMP/radio/net/wlan0"
game "file=\"$TMP/radio/asked\"; $come"
play || fail "a game that ended while WiFi was joining"
file="$TMP/radio/joined"
eval "$come"
[ -e "$file" ] || fail "the lab never asked for WiFi"
[ ! -e "$TMP/radio/up" ] || fail "WiFi stayed up after a game that ended while it was joining"

# What brings WiFi up may never answer: the way back to slot does not wait for it.
setup
radio
mkdir "$TMP/radio/net/wlan0"
supplicant 'exec sleep 40'
game "file=\"$TMP/radio/asked\"; $come"
begun=$(date +%s)
play || fail "a game that ended while WiFi did not answer"
took=$(($(date +%s) - begun))
[ -e "$TMP/radio/asked" ] || fail "the lab never asked for WiFi that does not answer"
[ "$took" -lt 25 ] || fail "back after ${took}s: it waited for WiFi that does not answer"

# The game ends while an address is asked for, and nothing says yet who asks: it is stopped too.
setup
radio
mkdir "$TMP/radio/net/wlan0"
supplicant ": > \"$TMP/radio/ctrl/wlan0\""
printf '#!/bin/sh\necho $$ > "%s"\nexec sleep 60\n' "$TMP/radio/dhcp.pid" > "$TMP/radio/dhcp"
chmod +x "$TMP/radio/dhcp"
AGS_UDHCPC="$TMP/radio/dhcp"
game "file=\"$TMP/radio/dhcp.pid\"; $come"
play || fail "a game that ended while an address was asked for"
[ -s "$TMP/radio/dhcp.pid" ] || fail "no address was asked for"
! kill -0 "$(cat "$TMP/radio/dhcp.pid")" 2> /dev/null || fail "an address is still asked for after the game"
# The tool that empties the address may hang with the driver: the way back does not wait for it.
setup
radio
mkdir "$TMP/radio/net/wlan0"
supplicant ": > \"$TMP/radio/ctrl/wlan0\""
printf '#!/bin/sh\ncase "$*" in *flush*) : > "%s"; exec sleep 30 ;; esac\n' "$TMP/radio/flushed" > "$TMP/radio/ip"
chmod +x "$TMP/radio/ip"
AGS_IP="$TMP/radio/ip"
game "file=\"$TMP/radio/asked\"; $come; echo 5 > \"$TMP/bat/capacity\"; exec sleep 60"
begun=$(date +%s)
play || true
took=$(($(date +%s) - begun))
[ -e "$TMP/radio/flushed" ] || fail "the address was not emptied after the game"
[ "$took" -lt 25 ] || fail "back after ${took}s: it waited for a driver that hangs"
grep -q poweroff "$TMP/calls" || fail "a driver that hangs kept the console on at 5 %"

# What brings WiFi up is slower than the script is patient, and would end by itself: it is stopped.
setup
radio
mkdir "$TMP/radio/net/wlan0"
supplicant "echo \$\$ > \"$TMP/radio/slow.pid\"
$told
sleep 13
: > \"$TMP/radio/up\""
game "file=\"$TMP/radio/slow.pid\"; $come"
play || fail "a game that ended while slow WiFi was joining"
[ -s "$TMP/radio/slow.pid" ] || fail "the lab never asked for slow WiFi"
if kill -0 "$(cat "$TMP/radio/slow.pid")" 2> /dev/null; then
	file="$TMP/radio/up"
	eval "$come"
	[ ! -e "$file" ] || fail "WiFi came up after the game"
	fail "WiFi is still on its way after the game"
fi
[ ! -e "$TMP/radio/up" ] || fail "WiFi came up after the game"

# What asks for an address may be stuck in the kernel, where KILL does not reach it.
setup
radio
mkdir "$TMP/radio/net/wlan0"
supplicant ": > \"$TMP/radio/ctrl/wlan0\""
printf '#!/bin/sh\necho $$ > "%s"\nexec touch "%s"\n' "$TMP/radio/dhcp.pid" "$TMP/disk/stuck" > "$TMP/radio/dhcp"
chmod +x "$TMP/radio/dhcp"
AGS_UDHCPC="$TMP/radio/dhcp"
if freeze; then
	game "file=\"$TMP/radio/dhcp.pid\"; $come; sleep 1"
	begun=$(date +%s)
	whole_sleep
	(PATH="$TMP/whole:$PATH"; play) || fail "a game that ended while the driver was stuck"
	took=$(($(date +%s) - begun))
	[ "$took" -lt 25 ] || fail "back after ${took}s: it waited for what is stuck in the kernel"
	kill -0 "$(cat "$TMP/radio/dhcp.pid")" 2> /dev/null || fail "nothing was stuck in the kernel"
else
	echo "port: not checked here, it takes root on Linux: a driver stuck in the kernel"
fi
thaw
unset LAB AGS_NET_SYS AGS_RUN AGS_CTRL_DIR AGS_UDHCPC AGS_WPA_SUPPLICANT AGS_WPA_CLI AGS_IP AGS_RFKILL

# An older slot would take the option for a normal start and put the shelf over the game.
setup
printf 'echo shelf > "%s"\n' "$TMP/shelf" > "$CARD/System/slot"
game 'sleep 1'
play || fail "a game beside an older slot"
[ ! -e "$TMP/shelf" ] || fail "an older slot was started over the game"
rm "$CARD/System/slot"
play || fail "a game without slot's binary"
mixer_is 63 "without the volume keys"

# What the game would run comes from its own files alone: its data folder is looked in first, and
# a script, a replay (which carries rules) or a library sent to Saves is not there. It stays on the card.
setup
mkdir -p "$SAVES/blobby/scripts" "$SAVES/blobby/replays"
echo evil > "$SAVES/blobby/scripts/bot.lua"
echo evil > "$SAVES/blobby/api.lua"
echo evil > "$SAVES/blobby/replays/one.bvr"
mkdir -p "$TMP/run/slot-port/data/blobby/rules"
echo evil > "$TMP/run/slot-port/data/blobby/rules/default.lua"
game "(cd \"\$XDG_DATA_HOME\" && find . -type f) > \"$TMP/seen\""
play || fail "a game with files sent to Saves"
[ "$(cat "$TMP/seen")" = ./blobby/config.xml ] || fail "the game reads more than its settings: $(cat "$TMP/seen")"
[ -f "$SAVES/blobby/scripts/bot.lua" ] && [ -f "$SAVES/blobby/api.lua" ] && [ -f "$SAVES/blobby/replays/one.bvr" ] \
	|| fail "a file of the player's was removed"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "the settings did not come back to Saves"

# Nor does it find what the game before it left in its home.
setup
mkdir -p "$TMP/run/slot-port/home/.config"
echo left > "$TMP/run/slot-port/home/.config/left"
echo 63 > "$TMP/run/slot-port/mixer"
game "(cd \"\$HOME\" && find . -type f) > \"$TMP/seen\""
play || fail "a game after another"
[ "$(cat "$TMP/seen")" = ./.asoundrc ] || fail "the game was left another's files: $(cat "$TMP/seen")"

# Settings the game left empty do not take the place of the player's.
setup
play || fail "a game before the one that empties its settings"
game ': > "$XDG_DATA_HOME/blobby/config.xml"'
play || fail "a game that emptied its settings"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "empty settings took the place of the player's"

game 'exit 3'
play && fail "a game that failed passed for one that did not"
mixer_is 63 "after a game that failed"
pad_gone "after a game that failed"

# Told to stop in the middle of a game, it leaves nothing running and the mixer as it was.
setup
rm -f "$TMP/port.pid"
game 'exec sleep 60'
play &
shell=$!
n=0
until [ -s "$TMP/port.pid" ] && [ -s "$TMP/pad.args" ]; do
	n=$((n + 1))
	[ "$n" -lt 100 ] || fail "the game to interrupt never started"
	sleep 0.1
done
sleep 1
mixer_is 55 "during the game"
kill "$(cat "$TMP/port.pid")"
wait "$shell" && fail "an interrupted game passed for one that ended well"
mixer_is 63 "after a TERM"
pad_gone "after a TERM"
game_gone "after a TERM"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "the settings were lost after a TERM"
[ ! -s "$TMP/calls" ] || fail "powered off after a TERM"

# Both files the game keeps its settings in, the player's before the ones Floppy ships. What else
# Floppy ships for its data folder is given to it and never lands in Saves.
setup
mkdir -p "$SAVES/blobby"
echo keys > "$SAVES/blobby/inputconfig.xml"
echo list > "$GAME/defaults/blobby/onlineserver.xml"
game "cat \"\$XDG_DATA_HOME/blobby/inputconfig.xml\" \"\$XDG_DATA_HOME/blobby/onlineserver.xml\" > \"$TMP/seen\"
echo mykeys > \"\$XDG_DATA_HOME/blobby/inputconfig.xml\""
play || fail "a game with two settings files"
[ "$(tr '\n' ' ' < "$TMP/seen")" = "keys list " ] || fail "the game was given: $(cat "$TMP/seen")"
[ "$(cat "$SAVES/blobby/inputconfig.xml")" = mykeys ] || fail "the player's buttons were lost"
[ ! -e "$SAVES/blobby/onlineserver.xml" ] || fail "a file that is not the player's went to Saves"

# The lid or a held power button never tells this script: the settings reach the card during the game.
setup
rm -f "$TMP/port.pid"
game 'exec sleep 8'
play &
shell=$!
n=0
until [ "$(cat "$SAVES/blobby/config.xml" 2> /dev/null)" = mine ]; do
	n=$((n + 1))
	[ "$n" -lt 50 ] || fail "the settings wait for the end of the game"
	sleep 0.1
done
wait "$shell" || fail "the game whose settings were kept on the way"

# Told twice to stop, while the game will not hear of it: it still ends its work.
setup
rm -f "$TMP/port.pid" "$TMP/pad.args"
game 'trap "" TERM
while :; do sleep 1; done'
play &
shell=$!
n=0
until [ -s "$TMP/port.pid" ] && [ -s "$TMP/pad.args" ]; do
	n=$((n + 1))
	[ "$n" -lt 100 ] || fail "the game to interrupt twice never started"
	sleep 0.1
done
sleep 0.5
kill "$(cat "$TMP/port.pid")"
sleep 1
kill "$(cat "$TMP/port.pid")"
wait "$shell" && fail "a game interrupted twice passed for one that ended well"
mixer_is 63 "after two TERMs"
game_gone "after two TERMs"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "the settings were lost after two TERMs"

# A folder sent in the place of the settings: the game has the ones Floppy ships, and it is said.
for odd in config.xml config.xml.new; do
	setup
	mkdir -p "$SAVES/blobby/$odd"
	play || fail "a folder named $odd kept the game out"
	[ "$(cat "$TMP/read")" = shipped ] || fail "no settings for the game beside a folder named $odd"
	grep -q "could not keep" "$TMP/out.log" || fail "a folder named $odd lost the settings in silence"
	[ -z "$(ls "$SAVES/blobby/$odd")" ] || fail "the settings went inside the folder $odd"
done

# A card that refuses what the game kept, as cp says it: a full one takes a piece first. slot is left a
# word, and the settings wait in /run for the next start, on that card alone.
refusing() { # WHAT CP SAYS
	real="$(command -v cp)"
	mkdir -p "$TMP/refuse"
	cat > "$TMP/refuse/cp" <<EOF
#!/bin/sh
for to; do :; done
case "\$to" in "$CARD/Saves/"*) printf m > "\$to"; echo "cp: error writing '\$to': $1" >&2; exit 1 ;; esac
exec "$real" "\$@"
EOF
	chmod +x "$TMP/refuse/cp"
}
refused_play() { (PATH="$TMP/refuse:$PATH"; play); }
word() { cat "$TMP/run/slot-unsaved" 2> /dev/null; }
last() { game "echo \"$1\" > \"\$XDG_DATA_HOME/blobby/config.xml\""; }
on_card() { cat "$SAVES/blobby/config.xml" 2> /dev/null; }
for said in "No space left on device=full" "Read-only file system=read-only" "Input/output error=error"; do
	setup
	last first
	play || fail "a game before the card refused"
	[ -z "$(word)" ] || fail "slot was left '$(word)' by a card that takes everything"
	refusing "${said%=*}"
	last second
	refused_play || fail "a card that refuses kept the game from ending"
	[ "$(word)" = "${said#*=}" ] || fail "'${said%=*}' was told to slot as '$(word)'"
	[ "$(on_card)" = first ] || fail "the settings before were lost: $(on_card)"
	[ ! -e "$SAVES/blobby/config.xml.new" ] || fail "a piece of the settings takes room on the card"
	# It leaves them as it found them.
	game "cp \"$TMP/read\" \"\$XDG_DATA_HOME/blobby/config.xml\""
	refused_play || fail "a card that refuses twice"
	[ "$(cat "$TMP/read")" = second ] || fail "refused twice, the game was given $(cat "$TMP/read")"
	play || fail "a card that takes them again"
	[ "$(cat "$TMP/read")" = second ] || fail "the settings refused were lost: $(cat "$TMP/read")"
	[ "$(on_card)" = second ] || fail "the settings refused never reached the card: $(on_card)"
	[ -z "$(word)" ] || fail "slot is still told '$(word)'"
	[ -z "$(find "$TMP/run/slot-port/owed" -type f)" ] || fail "settings on the card still wait for it"
done

# Another card, or settings that changed on the card since: what waits is not for them.
refusing "No space left on device"
setup
mkdir -p "$CARD/Config"
echo 0123abcd > "$CARD/Config/card-id.txt"
last first
play
last second
refused_play
echo 4567abcd > "$CARD/Config/card-id.txt"
game "exit 0"
play
[ "$(cat "$TMP/read")" = first ] || fail "a card was given the settings of another: $(cat "$TMP/read")"
echo first > "$SAVES/blobby/config.xml"
echo 0123abcd > "$CARD/Config/card-id.txt"
last third
play
[ "$(cat "$TMP/read")" = second ] || fail "the first card lost its settings to another"
last fourth
refused_play
echo restored > "$SAVES/blobby/config.xml"
play
[ "$(cat "$TMP/read")" = restored ] || fail "settings put back by the player were passed over"
grep -q "changed on the card" "$TMP/out.log" || fail "settings that gave way did so in silence"
# A name that is a path goes nowhere.
echo ../../x > "$CARD/Config/card-id.txt"
last fifth
refused_play
[ -s "$TMP/run/slot-port/owed/none/blobbyvolley2/blobby/config.xml" ] || fail "a card with a bad name lost its settings"

# The settings Floppy ships are nobody's: a card that refuses them lost nothing.
setup
last shipped
refused_play
[ -z "$(word)" ] || fail "slot was told the settings Floppy ships are lost"

# The console turned off during the game: the log says it, once.
setup
game 'exec sleep 5'
refused_play &
shell=$!
sleep 4
[ "$(grep -c "could not keep" "$TMP/out.log")" = 1 ] || fail "said $(grep -c "could not keep" "$TMP/out.log") times during the game"
wait "$shell" || fail "a game on a card that refuses"
rm -rf "$TMP/refuse"

# Settings left empty on the card, a copy cut short: the game has the ones Floppy ships.
setup
mkdir -p "$SAVES/blobby"
: > "$SAVES/blobby/config.xml"
play || fail "empty settings kept the game out"
[ "$(cat "$TMP/read")" = shipped ] || fail "the game was given empty settings"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "the settings did not take the place of the empty ones"

# Settings too big to be any: /run is small, and slot writes there.
setup
mkdir -p "$SAVES/blobby"
head -c 65537 /dev/zero > "$SAVES/blobby/config.xml"
play || fail "settings too big kept the game out"
[ "$(cat "$TMP/read")" = shipped ] || fail "the game was given settings too big to be any"
grep -q "too big" "$TMP/out.log" || fail "settings too big were left out in silence"

# Its data folder cannot be made ready: nothing starts, and nothing stays in /run.
setup
rm -rf "$GAME/defaults" "$TMP/heard"
mkdir -p "$GAME/defaults" "$SAVES/blobby"
echo file > "$GAME/defaults/blobby"
echo mine > "$SAVES/blobby/config.xml"
play && fail "a game without its settings started"
[ ! -e "$TMP/heard" ] || fail "the game ran without its data folder"
[ ! -e "$TMP/run/slot-port/data" ] || fail "a data folder half made was left in /run"

# No step to set: the mixer is left alone.
setup
game "sleep 1"
for VOLUME in "" lcd1x "5;reboot"; do
	play || true
	mixer_is 63 "after a game with '$VOLUME' for a volume"
	[ "$(cat "$TMP/heard")" = 63 ] || fail "the mixer moved for '$VOLUME'"
done
unset VOLUME

# A script killed half-way left the mixer low: the step from before is the one put back.
echo 63 > "$TMP/run/slot-port/mixer"
echo 20 > "$TMP/mixer"
play || true
mixer_is 63 "after a script killed half-way"

# Nothing but a known id starts anything.
for id in "" ../blobbyvolley2 'blobbyvolley2;reboot' '$(reboot)' '*' blobbyvolley; do
	setup
	printf '%s\n' "$id" > "$PORT"
	play && fail "started '$id'"
	[ ! -e "$TMP/run/slot-port" ] && [ ! -e "$CARD/Saves" ] || fail "'$id' left something behind"
done
setup
printf 'blobbyvolley2\r\n' > "$PORT"
play || fail "a line ended the Windows way was refused"

# At 5 % and not charging, the game stops and the console goes down by itself.
setup
game 'exec sleep 60'
echo 5 > "$TMP/bat/capacity"
play || true
[ "$(tr '\n' ' ' < "$TMP/calls")" = "sync  rmmod 8821cs sync  poweroff  " ] || fail "powered off as: $(cat "$TMP/calls")"
mixer_is 63 "before the power off"
pad_gone "before the power off"
[ "$(cat "$SAVES/blobby/config.xml")" = mine ] || fail "the settings were lost before the power off"

# The same for a game that will not hear of it.
setup
game 'trap "" TERM
while :; do sleep 1; done'
echo 5 > "$TMP/bat/capacity"
play || true
grep -q poweroff "$TMP/calls" || fail "a frozen game kept the console on at 5 %"
mixer_is 63 "before the power off of a frozen game"
game_gone "before the power off of a frozen game"

for state in "5 Charging" "5 Full" "6 Discharging" "? Discharging"; do
	setup
	game 'exec sleep 3'
	echo "${state% *}" > "$TMP/bat/capacity"
	echo "${state#* }" > "$TMP/bat/status"
	play || fail "the game was stopped at $state"
	[ ! -s "$TMP/calls" ] || fail "powered off at $state"
done

echo "port: all passed"
