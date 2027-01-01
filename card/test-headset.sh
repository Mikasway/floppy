#!/bin/sh
# headset.sh against stand-ins for bluetoothd's and bluealsa's tools.
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/headset.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0
H=AA:BB:CC:DD:EE:01
NEW=AA:BB:CC:DD:EE:02

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

# What bluetoothd knows is in $TMP/dev/<mac>, as `info` prints it.
device() {
	printf 'Device %s (public)\n\tName: %s\n\tAlias: %s\n\tIcon: %s\n\tPaired: %s\n\tTrusted: no\n\tConnected: %s\n' \
		"$1" "$2" "$2" "$3" "$4" "$5" > "$TMP/dev/$1"
}

reset() {
	rm -rf "$TMP/bin" "$TMP/dev" "$TMP"/*.log "$TMP/sound" "$TMP/mute"
	mkdir -p "$TMP/bin" "$TMP/dev"
	cat > "$TMP/bin/bluetoothctl" <<EOF
#!/bin/sh
T="$TMP"
EOF
	cat >> "$TMP/bin/bluetoothctl" <<'EOF'
echo "ctl $*" >> "$T/ctl.log"
one() {
	case "$1" in
	devices) for f in "$T"/dev/*; do [ -e "$f" ] && echo "Device $(basename "$f") some name"; done ;;
	info) cat "$T/dev/$2" 2> /dev/null || echo "Device $2 not available" ;;
	scan) [ ! -e "$T/near" ] || [ "$2" != on ] || mv "$T/near" "$T/dev/$(sed -n 's/^Device \([^ ]*\).*/\1/p' "$T/near")" ;;
	pair)
		if [ -e "$T/dev/$2" ] && [ ! -e "$T/refuses" ]; then
			sed 's/Paired: no/Paired: yes/' "$T/dev/$2" > "$T/new" && mv "$T/new" "$T/dev/$2"
			echo "Pairing successful"
		else
			echo "Failed to pair: org.bluez.Error.AuthenticationFailed"
		fi
		;;
	trust) echo "Changing $2 trust succeeded" ;;
	connect)
		[ -e "$T/mute" ] || echo "$2" | tr : _ > "$T/sound"
		echo "Connection successful"
		;;
	remove) rm -f "$T/dev/$2" ;;
	power) echo "Changing power on succeeded" ;;
	esac
}
case "${1:-}" in
--agent | "")
	[ -z "${1:-}" ] || echo "Agent registered"
	while read -r verb a b; do
		echo "said $verb $a $b" >> "$T/ctl.log"
		one "$verb" "$a" "$b"
	done
	;;
--timeout) ;;
*) one "$@" ;;
esac
EOF
	cat > "$TMP/bin/dbus-send" <<EOF
#!/bin/sh
echo '   array ['
echo '         object path "/org/bluealsa/hci0/dev_11_22_33_44_55_66/a2dpsnk/source"'
[ ! -s "$TMP/sound" ] || echo "         object path \"/org/bluealsa/hci0/dev_\$(cat "$TMP/sound")/a2dpsrc/sink\""
EOF
	for name in systemctl bluealsa killall; do
		printf '#!/bin/sh\necho "%s $*" >> "%s"\n' "$name" "$TMP/tools.log" > "$TMP/bin/$name"
	done
	printf '#!/bin/sh\n[ -e "%s/bluealsa-runs" ]\n' "$TMP" > "$TMP/bin/pidof"
	printf '#!/bin/sh\nexit 0\n' > "$TMP/bin/sleep"
	chmod 755 "$TMP"/bin/*
}

run() { PATH="$TMP/bin:$PATH" sh "$SCRIPT" "$@"; }

reset
run start || fail "start failed"
grep -q 'systemctl start bluetooth' "$TMP/tools.log" || fail "start left bluetoothd down"
grep -q 'ctl power on' "$TMP/ctl.log" || fail "start left the controller unpowered"
n=0
until grep -q 'bluealsa -p a2dp-source' "$TMP/tools.log" || [ "$n" -ge 100 ]; do n=$((n + 1)); done
grep -q 'bluealsa -p a2dp-source' "$TMP/tools.log" || fail "start left bluealsa down"

reset
: > "$TMP/bluealsa-runs"
run start || fail "a second start failed"
! grep -q 'bluealsa -p' "$TMP/tools.log" || fail "bluealsa started twice"
rm -f "$TMP/bluealsa-runs"

reset
run stop || fail "stop failed"
grep -q 'killall bluealsa' "$TMP/tools.log" || fail "stop left bluealsa up"
grep -q 'systemctl stop bluetooth' "$TMP/tools.log" || fail "stop left bluetoothd up"

# Paired headphones, new ones, a gamepad, and a beacon that gave no name.
reset
device "$H" 'My | Buds' audio-headset yes yes
device "$NEW" 'Studio é' audio-headphones no no
device AA:BB:CC:DD:EE:03 'Pad' input-gaming yes yes
device AA:BB:CC:DD:EE:04 'AA-BB-CC-DD-EE-04' audio-card no no
echo "$H" | tr : _ > "$TMP/sound"
run status > "$TMP/out"
printf 'DEV %s|yes|yes|yes|My | Buds\nDEV %s|no|no|no|Studio é\n' "$H" "$NEW" > "$TMP/want"
cmp -s "$TMP/want" "$TMP/out" || fail "status said: $(cat "$TMP/out")"

# A link without its sound is told apart.
rm -f "$TMP/sound"
run status | grep -q "^DEV $H|yes|yes|no|" || fail "a link alone passed for sound"

# An audio device that gives no icon is known by what it takes.
reset
device "$H" Box '' no no
printf '\tUUID: Audio Sink                (0000110b-0000-1000-8000-00805f9b34fb)\n' >> "$TMP/dev/$H"
run status | grep -q "^DEV $H|no|no|no|Box" || fail "an Audio Sink was left out"

reset
device "$NEW" Studio audio-headphones no no
run pair "$NEW" || fail "pair failed"
order=$(grep -nE 'said (pair|trust)|ctl connect' "$TMP/ctl.log" | sed 's/^[0-9]*://' | tr '\n' ';')
[ "$order" = "said pair $NEW ;said trust $NEW ;ctl connect $NEW;" ] || fail "pair went: $order"
! grep -q 'said scan' "$TMP/ctl.log" || fail "headphones at hand were looked for again"

# Forgotten by bluetoothd since the search: looked for again.
reset
device "$NEW" Studio audio-headphones no no
mv "$TMP/dev/$NEW" "$TMP/near"
run pair "$NEW" || fail "headphones found a while ago did not pair"

reset
device "$NEW" Studio audio-headphones no no
: > "$TMP/refuses"
run pair "$NEW" && fail "a refused pairing passed" || [ "$?" = 1 ] || fail "a refused pairing exited otherwise"
! grep -q 'ctl connect' "$TMP/ctl.log" || fail "refused headphones were connected"
rm -f "$TMP/refuses"

# Connected, but nothing to play to.
reset
device "$H" Buds audio-headset yes no
: > "$TMP/mute"
run connect "$H" && fail "headphones without sound passed for connected" || true

reset
device "$H" Buds audio-headset yes no
run connect "$H" || fail "connect failed"
run disconnect "$H" || fail "disconnect failed"
grep -q "ctl disconnect $H" "$TMP/ctl.log" || fail "disconnect asked nothing"
run forget "$H" || fail "forget failed"
[ ! -e "$TMP/dev/$H" ] || fail "forget kept the pairing"

for bad in "pair" "pair x" "connect AA:BB:CC:DD:EE:0;" "forget AA:BB:CC:DD:EE:011" "scan" "scan 1x" "sideways"; do
	# shellcheck disable=SC2086
	run $bad 2> /dev/null && rc=0 || rc=$?
	[ "$rc" = 2 ] || fail "'$bad' exited $rc, want 2"
done

if [ "$FAILS" -eq 0 ]; then
	echo "headset: all passed"
else
	echo "headset: $FAILS failed"
	exit 1
fi
