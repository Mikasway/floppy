#!/bin/sh
# port.sh and a game that must reach nobody: WiFi is off as long as it runs, SSH on or not, and the
# radio is as it was once it is over, however it ends.
set -eu
MSYS=winsymlinks:nativestrict
export MSYS

HERE="$(cd "$(dirname "$0")" && pwd)"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
CARD="$TMP/card"
RADIO="$TMP/rfkill/rfkill0/soft"
WLAN="$TMP/net/wlan0/operstate"

fail() {
	echo "port offline: $*" >&2
	[ ! -f "$TMP/out.log" ] || cat "$TMP/out.log" >&2
	exit 1
}

# setup ID PROGRAM WHAT-IT-DOES: a card with SSH on, and a console whose WiFi is up.
setup() {
	rm -rf "$CARD" "$TMP/run" "$TMP/calls" "$TMP/seen" "$TMP/port.pid" "$TMP/game.pid"
	mkdir -p "$CARD/System/external" "$CARD/System/PPSSPP/lib" "$CARD/Games/PORTS/$1" "$CARD/Config/ssh" \
		"$TMP/run" "$TMP/bat" "$TMP/bin" "$TMP/rfkill/rfkill0" "$TMP/rfkill/rfkill1" "$TMP/net/wlan0" "$TMP/net/lo"
	cp "$HERE/System/external/port.sh" "$CARD/System/external/"
	echo sdl > "$CARD/System/PPSSPP/lib/libSDL2-2.0.so.0"
	echo key > "$CARD/Config/ssh/authorized_keys"
	: > "$CARD/Config/wifi.conf"
	: > "$TMP/calls"
	echo bluetooth > "$TMP/rfkill/rfkill1/type"
	echo 1 > "$TMP/rfkill/rfkill1/soft"
	echo wlan > "$TMP/rfkill/rfkill0/type"
	echo 0 > "$RADIO"
	echo up > "$WLAN"
	echo unknown > "$TMP/net/lo/operstate"
	cat > "$CARD/System/slotlink.sh" <<EOF
echo "\$1 \$2" >> "$TMP/calls"
case "\$2" in
off) [ -e "$TMP/stuck" ] || { echo 1 > "$RADIO"; echo down > "$WLAN"; } ;;
start) echo 0 > "$RADIO"; echo up > "$WLAN" ;;
esac
EOF
	cat > "$TMP/bin/rfkill" <<EOF
#!/bin/sh
[ "\$*" != "unblock wifi" ] || echo 0 > "$RADIO"
EOF
	printf '#!/bin/sh\nexec sleep 1\n' > "$TMP/bin/sleep1"
	chmod +x "$TMP/bin/"*
	echo 'exec sleep 60' > "$CARD/Games/PORTS/$1/gptokeyb"
	cat > "$CARD/Games/PORTS/$1/$2" <<EOF
echo \$PPID > "$TMP/port.pid"
echo \$\$ > "$TMP/game.pid"
sleep 1
echo "\$(cat "$RADIO") \$(cat "$WLAN")" > "$TMP/seen"
echo "\$SDL_GAMECONTROLLERCONFIG" > "$TMP/pad"
$3
EOF
	echo "$1" > "$CARD/Games/PORTS/Game.port"
}
play() {
	SLOT_RUN="$TMP/run" AGS_PSY="$TMP/bat" AGS_AMIXER=true AGS_SYNC=true AGS_RMMOD=true AGS_POWEROFF=true \
		AGS_SLEEP="$TMP/bin/sleep1" AGS_LOADER=sh AGS_UDHCPC=true AGS_RFKILL="$TMP/bin/rfkill" \
		AGS_RFKILL_SYS="$TMP/rfkill" AGS_NET_SYS="$TMP/net" AGS_ASOUND="$TMP/none" \
		sh "$CARD/System/external/port.sh" "$CARD/Games/PORTS/Game.port" > "$TMP/out.log" 2>&1
}
mortys() { setup PocketMortysTE launch.sh "$1"; }
silent() { # WHEN
	[ "$(cat "$TMP/seen" 2> /dev/null)" = "1 down" ] || fail "$1: WiFi during the game: $(cat "$TMP/seen" 2> /dev/null)"
	! grep -q "wifi start" "$TMP/calls" || fail "$1: WiFi was started"
	[ "$(cat "$RADIO")" = "${2:-0}" ] || fail "$1: the radio was not left as it was"
}

mortys 'exit 0'
play || fail "a game that ends well did not"
silent "after a game"
grep -q "a:b0,b:b1,x:b3,y:b2," "$TMP/pad" || fail "the buttons are not the game's: $(cat "$TMP/pad")"
[ ! -e "$CARD/Saves" ] || fail "a game that keeps its own saves left something in Saves"

mortys 'kill -SEGV $$'
play && fail "a game that crashed passed for one that did not"
silent "after a crash"

mortys 'exec sleep 60'
play &
shell=$!
n=0
until [ -s "$TMP/seen" ]; do
	n=$((n + 1))
	[ "$n" -lt 100 ] || fail "the game to interrupt never started"
	sleep 0.1
done
kill "$(cat "$TMP/port.pid")"
wait "$shell" && fail "an interrupted game passed for one that ended well"
silent "after a TERM"
! kill -0 "$(cat "$TMP/game.pid")" 2> /dev/null || fail "the game still runs after a TERM"

# Turned off before the game, it stays off after it.
mortys 'exit 0'
echo 1 > "$RADIO"
echo down > "$WLAN"
play || fail "a game with the radio off already"
silent "with the radio off already" 1

# A radio that will not go off: the game does not start.
mortys 'exit 0'
: > "$TMP/stuck"
play && fail "the game started with WiFi up"
rm "$TMP/stuck"
[ ! -e "$TMP/seen" ] || fail "the game ran with WiFi up"
grep -q "still up" "$TMP/out.log" || fail "the game was kept out in silence"

# The other games keep the lab, and their buttons.
setup blobbyvolley2 blobby.aarch64 'exit 0'
play || fail "the game that may have WiFi"
grep -qx "wifi start" "$TMP/calls" || fail "the lab was lost for the other games"
! grep -qx "wifi off" "$TMP/calls" || fail "WiFi was cut for the other games"
grep -q "a:b1,b:b0,x:b2,y:b3," "$TMP/pad" || fail "the other games' buttons changed"

echo "port offline: all passed"
