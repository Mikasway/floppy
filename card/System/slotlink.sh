#!/bin/sh
set -u

NET="${AGS_NET_SYS:-/sys/class/net}"
RUN="${AGS_RUN:-/run}"

LINK_SSID="${AGS_LINK_SSID:-slotlink}"
LINK_PSK="${AGS_LINK_PSK:-slotlink0}"
LINK_FREQS="${AGS_LINK_FREQS:-5180 5200 5220 5240 5745 5765 5785 5805 5825}"
LINK_HOST_IP="${AGS_LINK_HOST_IP:-10.42.0.1/24}"
LINK_PEER_IP="${AGS_LINK_PEER_IP:-10.42.0.2/24}"
LINK_WAIT_S="${AGS_LINK_WAIT_S:-10}"
LINK_PIN_WAIT_S="${AGS_LINK_PIN_WAIT_S:-20}"
LINK_RESCAN="${AGS_LINK_RESCAN:-2}"
BT_SYS="${AGS_BT_SYS:-$NET/../bluetooth}"
BT_PID="$RUN/slotbt.pid"
LINK_AP_GLOBAL="${AGS_LINK_AP_GLOBAL:-}"
LINK_TRACE="${AGS_LINK_TRACE:-}"
LINK_MARK="$RUN/slotlink.session"
WIFI_MARK="$RUN/slotwifi.on"

WPA_SUPPLICANT="${AGS_WPA_SUPPLICANT:-wpa_supplicant}"
WPA_CLI="${AGS_WPA_CLI:-wpa_cli}"
IP="${AGS_IP:-ip}"
RFKILL="${AGS_RFKILL:-rfkill}"
UDHCPC="${AGS_UDHCPC:-udhcpc}"
RTK_HCIATTACH="${AGS_RTK_HCIATTACH:-rtk_hciattach}"
HCICONFIG="${AGS_HCICONFIG:-hciconfig}"
RANDOM_SRC="${AGS_RANDOM_SRC:-/proc/sys/kernel/random/uuid}"
UPTIME="${AGS_UPTIME:-/proc/uptime}"
CTRL_DIR="${AGS_CTRL_DIR:-/var/run/wpa_supplicant}"

trace() {
	[ -n "$LINK_TRACE" ] || return 0
	echo "slotlink: $(cut -d' ' -f1 "$UPTIME" 2>/dev/null) $*" >> "$LINK_TRACE" 2>/dev/null
	return 0
}

LINK_TRACE_KEEP="${AGS_LINK_TRACE_KEEP:-5}"

trace_attempt() {
	[ -n "$LINK_TRACE" ] || return 0
	if [ -f "$LINK_TRACE" ]; then
		from=$(grep -n -E ' (host|join): asked' "$LINK_TRACE" 2>/dev/null \
			| tail -n $((LINK_TRACE_KEEP - 1)) | head -n 1 | cut -d: -f1)
		if [ "$LINK_TRACE_KEEP" -le 1 ]; then
			: > "$LINK_TRACE" 2>/dev/null
		elif [ -n "$from" ]; then
			sed -n "$from,\$p" "$LINK_TRACE" > "$LINK_TRACE.tmp" 2>/dev/null \
				&& /bin/mv -f "$LINK_TRACE.tmp" "$LINK_TRACE"
		fi
	fi
	trace "$1 at $(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null)"
}

interfaces() {
	ls "$NET" 2>/dev/null | tr '\n' ' ' | sed 's/ $//'
}

# Bounds are read on a clock, in hundredths of a second since the start: rounds last longer where sleep
# takes whole seconds only, and WiFi coming up may set the date.
now() {
	read -r since _ < "$UPTIME"
	now=${since%.*}${since#*.}
}
# Starts a bound of $1 seconds, one at a time.
bound() {
	now
	bound=$((now + $1 * 100))
}
in_time() {
	now
	[ "$now" -lt "$bound" ]
}
nap() { sleep 0.25 2>/dev/null || sleep 1; }

wait_dev() {
	bound "$2"
	while [ ! -d "$NET/$1" ] && in_time; do nap; done
	[ -d "$NET/$1" ]
}

# Waits for a command this script started, $2 seconds at most, then kills it: 124. Looked at, not
# waited for: one stuck in the driver does not even hear KILL.
over() {
	bound "$2"
	while grep -q "^PPid:[[:space:]]*$$\$" "/proc/$1/status" 2>/dev/null; do
		in_time || {
			kill -9 "$1" 2>/dev/null
			return 124
		}
		nap
	done
	wait "$1"
}

# Runs a command, $1 seconds at most: a driver that hangs does not hold who asked, nor the pipe it may
# read this script through.
within() {
	most=$1
	shift
	"$@" > /dev/null 2>&1 &
	over "$!" "$most"
}

# A number kept in a file may be another program's by now: $2 is in the command line of the one meant.
still() {
	[ -n "$1" ] && tr '\0' ' ' 2>/dev/null < "/proc/$1/cmdline" | grep -qF -- "$2"
} 2>/dev/null

wifi_up() {
	wait_dev wlan0 10 || return 0
	trace "wlan0 present"
	# Longer than to stop: a driver that loads takes its time.
	within 10 $RFKILL unblock wifi || true
	within 10 $IP link set wlan0 up || true
}

# Starts a supplicant for $1 on the conf $2, in the background: "$!" is over once it is on its own. It
# keeps its number before it is one, and says its own later: this script may be killed in between.
supplicant_start() {
	/bin/sh -c 'echo "$$" > "$0"; exec "$@"' "$RUN/slotwpa.$1.pid" \
		$WPA_SUPPLICANT -B -P "$RUN/slotwpa.$1.pid" -i "$1" -c "$2" -Dnl80211 &
}

# The number is read each time: it changes when the supplicant goes to the background.
supplicant_there() {
	it=$(cat "$kept" 2>/dev/null)
	still "$it" "$kept"
}

# By its socket, then by its number: it may have no socket, or not answer there.
supplicant_stop() {
	kept="$RUN/slotwpa.$2.pid"
	if within 3 $WPA_CLI -p "$1" -i "$2" terminate; then
		bound 2
		while { [ -e "$1/$2" ] || supplicant_there; } && in_time; do nap; done
	fi
	if supplicant_there; then
		trace "$2: supplicant $it does not answer"
		kill "$it" 2>/dev/null
		bound 2
		while supplicant_there; do
			in_time || {
				kill -9 "$it" 2>/dev/null
				break
			}
			nap
		done
	fi
	/bin/rm -f "$kept"
	if [ -e "$1/$2" ]; then
		trace "$2: stale socket removed"
		/bin/rm -f "$1/$2"
	fi
	return 0
}

# "cut" says that a command was cut short: what is left to do keeps its mark, for the next time.
link_clear() {
	cut=
	supplicant_stop "$RUN/wpa_ap" wlan1
	within 3 $IP addr flush dev wlan1
	[ "$?" -ne 124 ] || cut=1
	/bin/rm -f "$RUN/slotlink-ap.conf" "$RUN/slotlink.ap"
	wifi_stop
	if [ -f "$RUN/slotlink-sta.conf" ]; then
		supplicant_stop "$CTRL_DIR" wlan0
		within 3 $IP addr flush dev wlan0
		if [ "$?" -eq 124 ]; then
			cut=1
		else
			/bin/rm -f "$RUN/slotlink-sta.conf"
		fi
	fi
}

link_wait() {
	p=0
	was=
	end=$(($(date +%s) + $3))
	while :; do
		state=$($WPA_CLI -p "$1" -i "$2" status 2>/dev/null | sed -n 's/^wpa_state=//p')
		if [ "$state" != "$was" ]; then
			trace "$2 ${state:-no answer}"
			was=$state
		fi
		[ "$state" = COMPLETED ] && return 0
		[ "$(date +%s)" -ge "$end" ] && return 1
		if [ "$4" -gt 0 ] && [ "$p" -gt 0 ] && [ $((p % $4)) -eq 0 ]; then
			case "$state" in
			DISCONNECTED | INACTIVE | SCANNING)
				$WPA_CLI -p "$1" -i "$2" scan ${5:+freq=$5} >/dev/null 2>&1
				;;
			esac
		fi
		sleep 0.25 2>/dev/null || sleep 1
		p=$((p + 1))
	done
}

pick_freq() {
	count=0
	for f in $LINK_FREQS; do
		count=$((count + 1))
	done
	seed=$(cat "$RANDOM_SRC" 2>/dev/null | tr -dc '0-9' | cut -c1-6)
	[ -n "$seed" ] || seed="$$$(cut -d' ' -f1 "$UPTIME" 2>/dev/null | tr -dc '0-9')"
	want=$(($(echo "1$seed" | cut -c1-9) % count))
	i=0
	for f in $LINK_FREQS; do
		if [ "$i" -eq "$want" ]; then
			echo "$f"
			return 0
		fi
		i=$((i + 1))
	done
}

link_host() {
	echo "$$" > "$LINK_MARK"
	trace_attempt "host: asked"
	link_clear
	wifi_up
	wait_dev wlan1 1 || {
		trace "host: no wlan1, interfaces: $(interfaces)"
		return 1
	}
	command -v "$WPA_SUPPLICANT" >/dev/null 2>&1 || {
		trace "host: no wpa_supplicant"
		return 1
	}

	freq=$(pick_freq)
	bssid=$(cat "$NET/wlan1/address" 2>/dev/null)
	[ -n "$bssid" ] || {
		trace "host: no wlan1 address"
		return 1
	}
	trace "host: channel $freq"

	/bin/mkdir -p "$RUN/wpa_ap"
	{
		echo "ctrl_interface=$RUN/wpa_ap"
		echo 'ap_scan=2'
		if [ -n "$LINK_AP_GLOBAL" ]; then
			printf '%s\n' "$LINK_AP_GLOBAL"
		fi
		echo 'network={'
		echo "	ssid=\"$LINK_SSID\""
		echo '	mode=2'
		echo "	frequency=$freq"
		echo '	key_mgmt=WPA-PSK'
		echo '	proto=RSN'
		echo '	pairwise=CCMP'
		echo "	psk=\"$LINK_PSK\""
		echo '}'
	} > "$RUN/slotlink-ap.conf"
	/bin/chmod 600 "$RUN/slotlink-ap.conf"

	$IP link set wlan1 up 2>/dev/null || true
	supplicant_start wlan1 "$RUN/slotlink-ap.conf" >"$RUN/slotlink-sup.err" 2>&1
	if ! wait "$!"; then
		trace "host: wpa_supplicant failed: $(tr '\n' ' ' < "$RUN/slotlink-sup.err" | sed 's/ $//')"
		/bin/rm -f "$RUN/slotlink-sup.err"
		return 1
	fi
	/bin/rm -f "$RUN/slotlink-sup.err"
	link_wait "$RUN/wpa_ap" wlan1 "$LINK_WAIT_S" 0 "" || {
		trace "host: wlan1 never came up in ${LINK_WAIT_S}s"
		return 1
	}
	$IP addr add "$LINK_HOST_IP" dev wlan1 2>/dev/null || true
	echo "$freq $bssid" > "$RUN/slotlink.ap"
	trace "host: addressed"
}

link_sta_conf() {
	{
		echo "ctrl_interface=$CTRL_DIR"
		echo 'network={'
		echo "	ssid=\"$LINK_SSID\""
		echo '	key_mgmt=WPA-PSK'
		echo "	psk=\"$LINK_PSK\""
		echo "	bssid=$2"
		echo "	scan_freq=$1"
		echo "	freq_list=$1"
		echo '}'
	} > "$RUN/slotlink-sta.conf"
	/bin/chmod 600 "$RUN/slotlink-sta.conf"
}

link_join() {
	freq="${1:-}"
	bssid="${2:-}"
	[ -n "$freq" ] && [ -n "$bssid" ] || return 2
	echo "$$" > "$LINK_MARK"
	trace_attempt "join: asked"
	link_clear
	wifi_up
	[ -d "$NET/wlan0" ] || {
		trace "join: no wlan0, interfaces: $(interfaces)"
		return 1
	}
	/bin/mkdir -p "$CTRL_DIR"
	$IP link set wlan0 up 2>/dev/null || true

	link_sta_conf "$freq" "$bssid"
	supplicant_stop "$CTRL_DIR" wlan0
	supplicant_start wlan0 "$RUN/slotlink-sta.conf" >/dev/null 2>&1
	if wait "$!"; then
		trace "join: attempt on $freq $bssid"
		if link_wait "$CTRL_DIR" wlan0 "$LINK_PIN_WAIT_S" "$LINK_RESCAN" "$freq"; then
			$IP addr add "$LINK_PEER_IP" dev wlan0 2>/dev/null || true
			trace "join: addressed"
			return 0
		fi
	fi
	trace "join: no host found"
	return 3
}

link_down() {
	trace "down"
	link_clear
	within 3 $IP link set wlan1 down
	[ "$?" -ne 124 ] || cut=1
	rmdir "$RUN/wpa_ap" 2>/dev/null || true
	[ -n "$cut" ] || /bin/rm -f "$LINK_MARK"
	return 0
}

link_warm() {
	trace "warm"
	wifi_up
	[ -d "$NET/wlan0" ] || return 1
	wait_dev wlan1 1
}

wifi_start() {
	[ -f "${1:-}" ] || return 3
	# Told to stop, it kills the command it is on, or it would raise wlan0 later. A supplicant half
	# started has six seconds to end, less than the callers' eight.
	grace=0
	trap 'over "$!" "$grace"; exit 3' TERM
	wifi_up
	[ -d "$NET/wlan0" ] || return 3
	/bin/mkdir -p "$CTRL_DIR"
	supplicant_stop "$CTRL_DIR" wlan0
	: > "$WIFI_MARK"
	grace=6
	supplicant_start wlan0 "$1" >/dev/null 2>&1
	wait "$!" || return 3
	grace=0
	bound 5
	while in_time; do
		$WPA_CLI -p "$CTRL_DIR" -i wlan0 ping 2>/dev/null | grep -q PONG && return 0
		nap
	done
	return 3
}

wifi_stop() {
	if [ -f "$RUN/udhcpc.wlan0.pid" ]; then
		it=$(cat "$RUN/udhcpc.wlan0.pid" 2>/dev/null)
		still "$it" udhcpc.wlan0.pid && kill "$it" 2>/dev/null
		/bin/rm -f "$RUN/udhcpc.wlan0.pid"
	fi
	[ -f "$WIFI_MARK" ] || return 0
	supplicant_stop "$CTRL_DIR" wlan0
	within 3 $IP addr flush dev wlan0
	# Cut short, it leaves the mark: the next start of slot tries again.
	[ "$?" -eq 124 ] || /bin/rm -f "$WIFI_MARK"
	return 0
}

wifi_off() {
	wifi_stop
	within 3 $IP link set wlan0 down || true
	within 3 $RFKILL block wifi || true
	return 0
}

# Two may want the Bluetooth radio, the invites between consoles (ble) and the headphones (headset):
# each leaves its mark, and it goes down with the last one.
bt_up() {
	: > "$RUN/slotbt.$1"
	within 3 $RFKILL unblock bluetooth || true
	if ! still "$(cat "$BT_PID" 2>/dev/null)" rtk_h5; then
		$RTK_HCIATTACH -n -s 115200 ttyS1 rtk_h5 >/dev/null 2>&1 &
		echo "$!" > "$BT_PID"
	fi
	bound 5
	while [ ! -e "$BT_SYS/hci0" ] && in_time; do nap; done
	[ -e "$BT_SYS/hci0" ] || return 1
	within 3 $HCICONFIG hci0 up
}

bt_down() {
	/bin/rm -f "$RUN/slotbt.$1"
	if [ -e "$RUN/slotbt.ble" ] || [ -e "$RUN/slotbt.headset" ]; then
		# bluetoothd lowers it as it stops.
		within 3 $HCICONFIG hci0 up || true
		return 0
	fi
	within 3 $HCICONFIG hci0 down || true
	if [ -f "$BT_PID" ]; then
		it=$(cat "$BT_PID" 2>/dev/null)
		still "$it" rtk_h5 && kill "$it" 2>/dev/null
		/bin/rm -f "$BT_PID"
	fi
	within 3 $RFKILL block bluetooth || true
	return 0
}

case "${1:-} ${2:-}" in
"wifi start") wifi_start "${3:-}" ;;
"wifi stop") wifi_stop ;;
"wifi off") wifi_off ;;
"link host") link_host ;;
"link join") link_join "${3:-}" "${4:-}" ;;
"bt up" | "bt down")
	case "${3:-ble}" in
	ble | headset) "bt_$2" "${3:-ble}" ;;
	*) exit 2 ;;
	esac
	;;
"link down") link_down ;;
"link warm") link_warm ;;
"link cool") exit 0 ;;
*)
	echo "usage: slotlink.sh link [host|join FREQ BSSID|down|warm|cool] | bt [up|down] [ble|headset] | wifi [start CONF|stop|off]" >&2
	exit 2
	;;
esac
