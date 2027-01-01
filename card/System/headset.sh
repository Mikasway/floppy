#!/bin/sh
# Bluetooth headphones, with what BaseOS ships: bluetoothd, bluetoothctl and bluealsa, which takes
# the sound through its ALSA device. The radio is raised before `start`, and lowered after `stop`,
# by `slotlink.sh bt up|down headset`. bluetoothd keeps the pairings in BaseOS's /data.
#
#   headset.sh start           bluetoothd and bluealsa up, the controller powered
#   headset.sh stop            both stopped
#   headset.sh status          the headphones known or found, one a line:
#                              DEV mac|paired|linked|sound|name      (yes or no)
#                              sound: bluealsa has a way to play to them
#   headset.sh scan SECS       looks for devices
#   headset.sh pair MAC        pairs, trusts and connects
#   headset.sh connect MAC | disconnect MAC | forget MAC
#
# 0 done, 1 not done, 2 asked for something else. bluetoothctl waits for bluetoothd for ever: it is
# never run without a limit.
set -u

CTL="${AGS_BLUETOOTHCTL:-bluetoothctl}"
SYSTEMCTL="${AGS_SYSTEMCTL:-systemctl}"
BLUEALSA="${AGS_BLUEALSA:-bluealsa}"
DBUS_SEND="${AGS_DBUS_SEND:-dbus-send}"
PIDOF="${AGS_PIDOF:-pidof}"
KILLALL="${AGS_KILLALL:-killall}"
TIMEOUT="${AGS_TIMEOUT:-timeout}"

ctl() {
	most=$1
	shift
	$TIMEOUT "$most" $CTL "$@" 2> /dev/null
}

nap() { sleep 0.5 2> /dev/null || sleep 1; }

mac_ok() {
	case "$1" in
	*[!0-9A-Fa-f:]*) return 1 ;;
	??:??:??:??:??:??) return 0 ;;
	esac
	return 1
}

# The headphones bluealsa can play to, as " MAC MAC ".
sounds() {
	echo " $($TIMEOUT 3 $DBUS_SEND --system --print-reply --dest=org.bluealsa /org/bluealsa \
		org.freedesktop.DBus.ObjectManager.GetManagedObjects 2> /dev/null \
		| sed -n 's|.*object path ".*/dev_\([0-9A-Fa-f_]*\)/a2dpsrc/sink".*|\1|p' | tr 'a-f_\n' 'A-F: ') "
}

has_sound() {
	case "$(sounds)" in
	*" $(echo "$1" | tr 'a-f' 'A-F') "*) return 0 ;;
	esac
	return 1
}

# The sound follows the link by a moment.
sound_soon() {
	n=0
	until has_sound "$1"; do
		n=$((n + 1))
		[ "$n" -lt 12 ] || return 1
		nap
	done
}

start() {
	$SYSTEMCTL start bluetooth > /dev/null 2>&1 || return 1
	# Before any headphones connect: without it they are given no sound, and leave at once.
	$PIDOF bluealsa > /dev/null 2>&1 || $BLUEALSA -p a2dp-source > /dev/null 2>&1 < /dev/null &
	n=0
	until ctl 3 power on < /dev/null | grep -q succeeded; do
		n=$((n + 1))
		[ "$n" -lt 6 ] || return 1
		nap
	done
}

stop() {
	$KILLALL bluealsa > /dev/null 2>&1
	$SYSTEMCTL stop bluetooth > /dev/null 2>&1
	return 0
}

# One bluetoothctl for them all: a search may find dozens of devices.
status() {
	heard="$(sounds)"
	ctl 5 devices < /dev/null | sed -n 's/^.*Device \([0-9A-Fa-f:]\{17\}\) .*/info \1/p' | ctl 5 \
		| sed 's/\x1b\[[0-9;]*[A-Za-z]//g' | awk -v heard="$heard" '
function yes(v) { return v == "yes" ? "yes" : "no" }
function flush() {
	if (mac != "" && audio) {
		if (name == "") name = alias
		bare = toupper(name); gsub(/-/, ":", bare)
		if (paired == "yes" || (name != "" && bare != mac))
			printf "DEV %s|%s|%s|%s|%s\n", mac, yes(paired), yes(linked), \
				index(heard, " " mac " ") ? "yes" : "no", name
	}
	mac = ""
}
{ gsub(/[[:cntrl:]]/, " "); sub(/^ +/, ""); sub(/ +$/, "") }
/^Device [0-9A-Fa-f:]+ \(/ { flush(); mac = toupper($2); name = alias = paired = linked = ""; audio = 0; next }
/^Name: / { name = substr($0, 7) }
/^Alias: / { alias = substr($0, 8) }
/^Paired: / { paired = $2 }
/^Connected: / { linked = $2 }
/^Icon: audio-/ || /^UUID: Audio Sink / { audio = 1 }
END { flush() }'
	return 0
}

known() { ctl 5 info "$1" < /dev/null | grep -qi "^Device $1 ("; }

# Waits for bluetoothctl to have said $1, $2 half-seconds at most.
said() {
	n=0
	until grep -qE "$1" "$OUT"; do
		n=$((n + 1))
		[ "$n" -lt "$2" ] || return 1
		nap
	done
}

# In one bluetoothctl, once its agent is in: bluetoothd keeps no pairing made without one. It also
# forgets, half a minute after a search, what the search found: it is looked for again.
pair() {
	OUT="$(mktemp)" || return 1
	{
		said 'Agent registered' 10
		if ! known "$1"; then
			echo "scan on"
			n=0
			until known "$1" || [ "$n" -ge 20 ]; do
				n=$((n + 1))
				nap
			done
			echo "scan off"
		fi
		echo "pair $1"
		said 'Pairing successful|Failed to pair|not available' 60
		echo "trust $1"
		said 'trust succeeded|Failed to set trust|not available.*not available' 6
	} | ctl 60 --agent NoInputNoOutput > "$OUT"
	rm -f "$OUT"
	ctl 5 info "$1" < /dev/null | grep -q 'Paired: yes' || return 1
	join "$1"
}

join() {
	ctl 20 connect "$1" < /dev/null > /dev/null
	sound_soon "$1"
}

case "${1:-}" in
start) start ;;
stop) stop ;;
status) status ;;
scan)
	case "${2:-}" in
	"" | *[!0-9]*) exit 2 ;;
	esac
	ctl $(($2 + 3)) --timeout "$2" scan on < /dev/null > /dev/null
	exit 0
	;;
pair | connect | disconnect | forget)
	mac_ok "${2:-}" || exit 2
	case "$1" in
	pair) pair "$2" ;;
	connect) join "$2" ;;
	disconnect) ctl 10 disconnect "$2" < /dev/null > /dev/null ;;
	forget) ctl 10 remove "$2" < /dev/null > /dev/null ;;
	esac
	;;
*)
	echo "usage: headset.sh start | stop | status | scan SECS | pair MAC | connect MAC | disconnect MAC | forget MAC" >&2
	exit 2
	;;
esac
