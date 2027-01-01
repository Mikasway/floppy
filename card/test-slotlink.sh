#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/slotlink.sh"
TMP="$(mktemp -d)"
trap 'thaw; rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0
# The one of the system: what the fakes wait is not counted as the script's.
REAL_SLEEP=$(command -v sleep)

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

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

# Waits until $1 is true, ten seconds at most.
soon() {
	tries=0
	until eval "$1"; do
		[ "$tries" -lt 100 ] || return 1
		tries=$((tries + 1))
		sleep 0.1
	done
}

make_fake() {
	name="$1"
	out="$2"
	shift 2
	{
		echo '#!/bin/sh'
		echo "printf '%s\\n' \"\$*\" >> \"$out\""
		for line in "$@"; do echo "$line"; done
		echo 'exit 0'
	} > "$TMP/bin/$name"
	chmod 755 "$TMP/bin/$name"
}

reset() {
	rm -rf "$TMP/bt" "$TMP/net" "$TMP/run" "$TMP/ctrl" "$TMP"/*.log "$TMP/bin"
	mkdir -p "$TMP/net/wlan0" "$TMP/net/wlan1" "$TMP/run" "$TMP/ctrl" "$TMP/modules" "$TMP/bin"
	: > "$TMP/modules/8821cs.ko"
	if [ "$1" = yes ]; then
		echo "8821cs 2863104 0 - Live 0x0" > "$TMP/proc-modules"
	else
		: > "$TMP/proc-modules"
	fi
	make_fake wpa_cli "$TMP/cli.log" 'case "$*" in *ping*) echo PONG; exit 0;; esac' 'echo "wpa_state=${FAKE_STATE:-COMPLETED}"'
	make_fake wpa_supplicant "$TMP/sup.log"
	make_fake ip "$TMP/ip.log"
	make_fake rfkill "$TMP/rfkill.log"
	make_fake insmod "$TMP/mod.log"
	make_fake legacy "$TMP/legacy.log"
	make_fake udhcpc "$TMP/dhcp.log"
	make_fake rtk_hciattach "$TMP/hciattach.log"
	make_fake hciconfig "$TMP/hciconfig.log"
	echo 02:11:22:33:44:55 > "$TMP/net/wlan1/address"
	mkdir -p "$TMP/bt/hci0"
	printf 'network={\n\tssid="Home"\n\tpsk="hunter22"\n}\n' > "$TMP/wifi.conf"
}

run() {
	shift
	PATH="$TMP/bin:$PATH" \
		AGS_MODULES="$TMP/modules" AGS_NET_SYS="$TMP/net" AGS_RUN="$TMP/run" \
		AGS_CTRL_DIR="$TMP/ctrl" AGS_PROC_MODULES="$TMP/proc-modules" \
		AGS_WPA_SUPPLICANT="$TMP/bin/wpa_supplicant" AGS_WPA_CLI="$TMP/bin/wpa_cli" \
		AGS_IP="$TMP/bin/ip" AGS_INSMOD="$TMP/bin/insmod" AGS_UDHCPC="$TMP/bin/udhcpc" \
		AGS_RFKILL="$TMP/bin/rfkill" AGS_RTK_HCIATTACH="$TMP/bin/rtk_hciattach" \
		AGS_HCICONFIG="$TMP/bin/hciconfig" AGS_BT_SYS="$TMP/bt" AGS_LINK_TRACE="$TMP/trace.log" \
		AGS_LINK_WAIT_S="${WAIT_S:-1}" AGS_LINK_PIN_WAIT_S="${WAIT_S:-1}" \
		sh "$SCRIPT" "$@"
}

reset yes
run absent link host && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "host exited $rc"
grep -q 'ap_scan=2' "$TMP/run/slotlink-ap.conf" || fail "host AP scans before starting"
grep -E -q '^(5180|5200|5220|5240|5745|5765|5785|5805|5825) ..:..:..:..:..:..$' "$TMP/run/slotlink.ap" || fail "host wrote no channel and BSSID"
ap_freq=$(cut -d' ' -f1 "$TMP/run/slotlink.ap")
grep -q "frequency=$ap_freq\$" "$TMP/run/slotlink-ap.conf" || fail "host AP not on the published channel"
grep -q ' 02:11:22:33:44:55$' "$TMP/run/slotlink.ap" || fail "host published the wrong BSSID"
grep -q 'mode=2' "$TMP/run/slotlink-ap.conf" || fail "host config is not an AP"
grep -q 'addr add 10.42.0.1/24 dev wlan1' "$TMP/ip.log" || fail "host not addressed"
[ -f "$TMP/run/slotlink.session" ] || fail "host left no session mark"

reset yes
export FAKE_STATE=SCANNING
run absent link host && rc=0 || rc=$?
unset FAKE_STATE
[ "$rc" = 1 ] || fail "dead AP exited $rc, want 1"
grep -q 'addr add' "$TMP/ip.log" 2>/dev/null && fail "dead AP was addressed"

grep -q 'host: wlan1 never came up' "$TMP/trace.log" || fail "dead AP left no reason in the trace"

reset yes
rm -rf "$TMP/net/wlan1"
run absent link host && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "host with no wlan1 exited $rc, want 1"
grep -q 'host: no wlan1, interfaces: wlan0' "$TMP/trace.log" || fail "a missing wlan1 left no reason in the trace"

reset yes
make_fake wpa_supplicant "$TMP/sup.log" 'echo "nl80211: AP mode not supported" >&2' 'exit 1'
run absent link host && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "host with a failing supplicant exited $rc, want 1"
grep -q 'host: wpa_supplicant failed: nl80211: AP mode not supported' "$TMP/trace.log" \
	|| fail "a failing supplicant left no reason in the trace"

reset yes
echo 'slotlink: 1.00 join: asked' > "$TMP/trace.log"
echo 'the first attempt' >> "$TMP/trace.log"
for n in 1 2 3 4; do run absent link host >/dev/null; done
grep -q 'the first attempt' "$TMP/trace.log" || fail "four new links dropped the first of five attempts"
run absent link host >/dev/null
grep -q 'the first attempt' "$TMP/trace.log" && fail "a sixth link kept the oldest attempt"
[ "$(grep -c 'host: asked' "$TMP/trace.log")" = 5 ] || fail "the trace does not hold the last five attempts"
[ "$(grep -c 'host: addressed' "$TMP/trace.log")" = 5 ] || fail "a kept attempt lost its lines"

reset yes
rm -rf "$TMP/net/wlan0"
run absent link join 5180 02:11:22:33:44:55 && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "join with no wlan0 exited $rc, want 1"
grep -q 'join: no wlan0' "$TMP/trace.log" || fail "a missing wlan0 left no reason in the trace"

reset yes
run absent link join 5180 02:11:22:33:44:55 && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "join exited $rc"
grep -q 'bssid=02:11:22:33:44:55' "$TMP/run/slotlink-sta.conf" || fail "join not pinned to the BSSID"
grep -q 'scan_freq=5180' "$TMP/run/slotlink-sta.conf" || fail "join not pinned to the channel"
grep -q 'freq_list=5180' "$TMP/run/slotlink-sta.conf" || fail "join has no freq_list"
grep -q 'addr add 10.42.0.2/24 dev wlan0' "$TMP/ip.log" || fail "join not addressed"

reset yes
export FAKE_STATE=SCANNING
run absent link join 5180 02:11:22:33:44:55 && rc=0 || rc=$?
unset FAKE_STATE
[ "$rc" = 3 ] || fail "join with no host exited $rc, want 3"
[ "$(grep -c -- '-i wlan0' "$TMP/sup.log")" = 1 ] || fail "join did not make exactly one attempt"

reset yes
run absent link join && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "join with no arguments exited $rc, want 2"

reset yes
run absent link join 5180 02:11:22:33:44:55 >/dev/null
run absent link host >/dev/null
run absent link down && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "down exited $rc"
for f in slotlink.ap slotlink-ap.conf slotlink-sta.conf slotlink.session; do
	[ -e "$TMP/run/$f" ] && fail "down left $f"
done

reset yes
run absent link cool && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "cool exited $rc"
[ -e "$TMP/mod.log" ] && fail "cool touched the driver"

reset no
run absent link warm >/dev/null || true
[ -e "$TMP/mod.log" ] && fail "insmod on BaseOS"

reset yes
make_fake wpa_cli "$TMP/cli.log" 'sleep 0.3' 'echo "wpa_state=SCANNING"'
t0=$(date +%s)
run absent link join 5180 02:11:22:33:44:55 >/dev/null && rc=0 || rc=$?
t1=$(date +%s)
[ "$rc" = 3 ] || fail "slow join exited $rc, want 3"
[ $((t1 - t0)) -le 4 ] || fail "a 2 s join took $((t1 - t0)) s with a slow wpa_cli"

reset yes
run absent wifi start "$TMP/wifi.conf" >/dev/null
: > "$TMP/cli.log"
run absent link host >/dev/null || true
grep -q terminate "$TMP/cli.log" || fail "a link left the wifi supplicant on wlan0"
[ ! -e "$TMP/run/slotwifi.on" ] || fail "a link left the wifi mark"

reset yes
run absent wifi start "$TMP/wifi.conf" >/dev/null
run absent link join 5180 02:11:22:33:44:55 >/dev/null
: > "$TMP/cli.log"
: > "$TMP/ip.log"
run absent wifi stop && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "wifi stop during a link exited $rc"
grep -q terminate "$TMP/cli.log" && fail "a late wifi stop took the link's supplicant down"
grep -q 'addr flush dev wlan0' "$TMP/ip.log" && fail "a late wifi stop flushed the link's address"

reset yes
: > "$TMP/cli.log"
run absent wifi stop && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "wifi stop with nothing up exited $rc"
grep -q terminate "$TMP/cli.log" && fail "wifi stop with nothing up touched wlan0"

reset yes
run absent wifi start "$TMP/wifi.conf" && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "wifi start exited $rc"
grep -q -- "-i wlan0 -c $TMP/wifi.conf" "$TMP/sup.log" || fail "wifi start did not start the supplicant on the conf"
grep -q 'unblock wifi' "$TMP/rfkill.log" || fail "wifi start did not unblock wifi"
grep -q 'link set wlan0 up' "$TMP/ip.log" || fail "wifi start did not raise wlan0"

reset yes
run absent wifi start "$TMP/no-such.conf" && rc=0 || rc=$?
[ "$rc" = 3 ] || fail "wifi start with no conf exited $rc, want 3"
[ ! -e "$TMP/sup.log" ] || fail "wifi start with no conf started the supplicant"

reset yes
rmdir "$TMP/net/wlan0"
run absent wifi start "$TMP/wifi.conf" && rc=0 || rc=$?
[ "$rc" = 3 ] || fail "wifi start with no wlan0 exited $rc, want 3"
[ ! -e "$TMP/sup.log" ] || fail "wifi start with no wlan0 started the supplicant"

reset yes
run absent wifi start "$TMP/wifi.conf" >/dev/null
run absent wifi stop && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "wifi stop exited $rc"
grep -q terminate "$TMP/cli.log" || fail "wifi stop left the supplicant running"
grep -q 'addr flush dev wlan0' "$TMP/ip.log" || fail "wifi stop kept wlan0's address"

# A driver that hangs: whoever asked is not held. The mark stays, for the next start to try again.
for verb in "wifi stop" "wifi off" "link down"; do
	reset yes
	run absent wifi start "$TMP/wifi.conf" >/dev/null
	make_fake ip "$TMP/ip.log" 'case "$*" in *flush* | *down*) exec sleep 25 ;; esac'
	make_fake rfkill "$TMP/rfkill.log" 'case "$*" in block*) exec sleep 25 ;; esac'
	[ "$verb" != "link down" ] || : > "$TMP/run/slotlink-sta.conf"
	t0=$(date +%s)
	run absent $verb || true
	t1=$(date +%s)
	grep -q 'addr flush dev wlan0' "$TMP/ip.log" || fail "$verb did not get to the address"
	[ $((t1 - t0)) -lt 20 ] || fail "$verb took $((t1 - t0)) s with a driver that hangs"
	[ -e "$TMP/run/slotwifi.on" ] || fail "$verb cut short left no mark"
done

# Stuck in the kernel, it does not even hear KILL.
reset yes
if freeze; then
	run absent wifi start "$TMP/wifi.conf" >/dev/null
	make_fake ip "$TMP/ip.log" "case \"\$*\" in *flush*) echo \$\$ > \"$TMP/stuck.pid\"; exec touch \"$TMP/disk/stuck\" ;; esac"
	t0=$(date +%s)
	run absent wifi stop || true
	t1=$(date +%s)
	if [ $((t1 - t0)) -ge 15 ]; then
		fail "wifi stop took $((t1 - t0)) s with a driver stuck in the kernel"
	else
		kill -0 "$(cat "$TMP/stuck.pid")" 2>/dev/null || fail "nothing was stuck in the kernel"
	fi
else
	echo "slotlink: not checked here, it takes root on Linux: a driver stuck in the kernel"
fi
thaw

# A supplicant as the real one: it goes to the background, says its number where -P asks, and listens
# where its conf says, if it does. TERM ends it.
real_supplicant() {
	cat > "$TMP/bin/wpa_supplicant" <<EOF
#!/bin/sh
if [ "\$1" = --there ]; then
	trap 'rm -f "\$3"; exit 0' TERM
	[ -z "\$2" ] || echo "\$\$" > "\$2"
	[ -z "\$3" ] || : > "\$3"
	echo "\$\$" > "$TMP/there.pid"
	n=0; while [ "\$n" -lt 300 ]; do n=\$((n + 1)); $REAL_SLEEP 0.1; done
	exit 0
fi
pid= dev=
while [ "\$#" -gt 0 ]; do
	case "\$1" in
	-P) pid=\$2; shift ;;
	-i) dev=\$2; shift ;;
	-c) conf=\$2; shift ;;
	esac
	shift
done
dir=\$(sed -n 's/^ctrl_interface=//p' "\$conf")
"\$0" --there "\$pid" "\${dir:+\$dir/\$dev}" > /dev/null 2>&1 &
until [ -s "$TMP/there.pid" ]; do $REAL_SLEEP 0.1; done
EOF
}
there() { [ -s "$TMP/there.pid" ] && kill -0 "$(cat "$TMP/there.pid")" 2>/dev/null; }
gone() {
	n=0
	while there && [ "$n" -lt 10 ]; do n=$((n + 1)); sleep 0.1; done
	! there || { fail "$1"; kill -9 "$(cat "$TMP/there.pid")"; }
	rm -f "$TMP/there.pid"
}

# Its conf says nowhere to listen: it cannot be asked to stop.
reset yes
real_supplicant
make_fake wpa_cli "$TMP/cli.log" 'exit 1'
run absent wifi start "$TMP/wifi.conf" >/dev/null || true
there || fail "the supplicant without a socket never started"
run absent wifi stop || fail "wifi stop failed on a supplicant without a socket"
gone "wifi stop left a supplicant without a socket running"

# It is there and does not answer, at once or for long: without its socket nothing would reach it again.
for answer in 'exit 1' 'exec sleep 10'; do
	for verb in "wifi stop" "link down"; do
		reset yes
		real_supplicant
		{ echo "ctrl_interface=$TMP/ctrl"; cat "$TMP/wifi.conf"; } > "$TMP/deaf.conf"
		run absent wifi start "$TMP/deaf.conf" >/dev/null || true
		make_fake wpa_cli "$TMP/cli.log" "$answer"
		run absent $verb || true
		gone "$verb left a supplicant that does not answer running ($answer)"
		[ ! -e "$TMP/ctrl/wlan0" ] || fail "$verb left the socket of a supplicant that does not answer"
		grep -q 'addr flush dev wlan0' "$TMP/ip.log" || fail "$verb kept the address of a supplicant that does not answer"
	done
done
for side in "host" "join 5180 02:11:22:33:44:55"; do
	reset yes
	real_supplicant
	run absent link $side >/dev/null || fail "link $side failed with a supplicant that is there"
	make_fake wpa_cli "$TMP/cli.log" 'exit 1'
	run absent link down || true
	gone "link down left the supplicant of link $side running"
done

# The number kept for a program that ended may be another's by now.
for kept in "udhcpc.wlan0.pid wifi stop" "slotbt.pid bt down" "slotwpa.wlan0.pid wifi stop"; do
	reset yes
	sleep 30 &
	other=$!
	echo "$other" > "$TMP/run/${kept%% *}"
	: > "$TMP/run/slotwifi.on"
	run absent ${kept#* } || true
	kill "$other" 2>/dev/null || fail "${kept#* } stopped another program, whose number was in ${kept%% *}"
	[ ! -e "$TMP/run/${kept%% *}" ] || fail "${kept#* } left ${kept%% *}"
done
reset yes
sleep 30 &
other=$!
echo "$other" > "$TMP/run/slotbt.pid"
run absent bt up || true
soon 'grep -q "ttyS1 rtk_h5" "$TMP/hciattach.log" 2>/dev/null' || fail "bt up took another program for the controller's"
kill "$other" 2>/dev/null || true

# Those that are still theirs are stopped.
stays='n=0; while [ "$n" -lt 100 ]; do n=$((n + 1)); sleep 0.1; done'
reset yes
make_fake udhcpc "$TMP/dhcp.log" "$stays"
"$TMP/bin/udhcpc" -i wlan0 -p /run/udhcpc.wlan0.pid &
other=$!
echo "$other" > "$TMP/run/udhcpc.wlan0.pid"
soon '[ -s "$TMP/dhcp.log" ]' || fail "what asks for an address never started"
run absent wifi stop || true
soon '! kill -0 "$other" 2>/dev/null' || fail "wifi stop left what asks for an address running"
make_fake rtk_hciattach "$TMP/hciattach.log" "$stays"
run absent bt up || true
other=$(cat "$TMP/run/slotbt.pid")
soon '[ -s "$TMP/hciattach.log" ]' || fail "bt up never attached the controller"
run absent bt up || true
[ "$(cat "$TMP/run/slotbt.pid")" = "$other" ] || fail "bt up attached the controller twice"
run absent bt down || true
soon '! kill -0 "$other" 2>/dev/null' || fail "bt down left the controller attached"

# Slot reads what wifi stop says through a pipe: what is stuck does not hold that pipe.
reset yes
if freeze; then
	run absent wifi start "$TMP/wifi.conf" >/dev/null
	make_fake ip "$TMP/ip.log" "case \"\$*\" in *flush*) exec touch \"$TMP/disk/stuck\" ;; esac"
	t0=$(date +%s)
	said=$(run absent wifi stop 2>&1) || true
	t1=$(date +%s)
	[ $((t1 - t0)) -lt 15 ] || fail "wifi stop held its output $((t1 - t0)) s with a driver stuck in the kernel"
	[ -z "$said" ] || fail "wifi stop said: $said"
else
	echo "slotlink: not checked here, it takes root on Linux: what holds the output of wifi stop"
fi
thaw

# Cut short after a real link, link down leaves its marks, and the next one ends the work.
for side in "host" "join 5180 02:11:22:33:44:55"; do
	for hang in '*flush*' '*wlan1?down*'; do
		case "$side $hang" in join*wlan1*) continue ;; esac
		reset yes
		run absent link $side >/dev/null || fail "link $side failed"
		make_fake ip "$TMP/ip.log" "case \"\$*\" in $hang) exec sleep 25 ;; esac"
		run absent link down || true
		[ -e "$TMP/run/slotlink.session" ] || fail "link down cut short on $hang after link $side left no mark"
		[ "$side" = host ] || [ -e "$TMP/run/slotlink-sta.conf" ] || fail "link down cut short forgot the address of link $side"
		make_fake ip "$TMP/ip.log"
		: > "$TMP/ip.log"
		run absent link down || true
		case "$side" in host) dev=wlan1 ;; *) dev=wlan0 ;; esac
		grep -q "addr flush dev $dev" "$TMP/ip.log" || fail "the address link $side left was not emptied the next time"
		for f in slotlink.session slotlink-sta.conf; do
			[ ! -e "$TMP/run/$f" ] || fail "link down that ended well after link $side left $f"
		done
	done
done

# Bluetooth hangs too, and slot waits for it before a game.
for verb in "bt up" "bt down"; do
	for hang in rfkill hciconfig; do
		reset yes
		make_fake $hang "$TMP/$hang.log" 'exec sleep 15'
		t0=$(date +%s)
		run absent $verb || true
		t1=$(date +%s)
		[ -s "$TMP/$hang.log" ] || fail "$verb never called $hang"
		[ $((t1 - t0)) -lt 10 ] || fail "$verb took $((t1 - t0)) s with a $hang that hangs"
	done
done

# Bounds are in seconds, also where sleep takes whole ones only. What is looked at is how long the script
# asked to sleep, not how long it took: a busy machine makes each nap longer, never more of them for a
# bound read on a clock, and one counted in rounds takes four times more. A command that is not over at
# once costs a nap: each limit leaves room for those on the way, and none for a bound twice as long, but
# for the one second wlan1 has.
whole() {
	make_fake sleep "$TMP/sleep.log" '[ "$1" != 0.25 ] || exit 1' "exec $REAL_SLEEP \"\$@\""
	count
}
count() {
	: > "$TMP/sleep.log"
	t0=$(date +%s)
}
# Less than $1 seconds asked for since `count`, by $2. None at all is a wait that never sleeps, which
# takes a whole processor: the clock is for that one too, far from what a busy machine needs.
naps() {
	t1=$(date +%s)
	naps=$(awk '$1 != 0.25 { s += $1 } END { printf "%d", s }' "$TMP/sleep.log")
	[ "$naps" -lt "$1" ] || fail "$2 slept $naps s with a sleep of whole seconds"
	[ "$naps" -ge 1 ] || fail "$2 waited without a sleep"
	[ $((t1 - t0)) -lt 20 ] || fail "$2 took $((t1 - t0)) s with a sleep of whole seconds"
}
reset yes
run absent wifi start "$TMP/wifi.conf" >/dev/null
make_fake ip "$TMP/ip.log" "case \"\$*\" in *flush*) exec $REAL_SLEEP 25 ;; esac"
whole
run absent wifi stop || true
naps 6 "wifi stop"
reset yes
real_supplicant
whole
make_fake wpa_cli "$TMP/cli.log" 'exit 1'
run absent wifi start "$TMP/wifi.conf" >/dev/null || true
naps 10 "wifi start without an answer"
make_fake wpa_cli "$TMP/cli.log"
cp "$TMP/there.pid" "$TMP/run/slotwpa.wlan0.pid"
sed -i "s/^trap .*/trap '' TERM/; s/^	trap .*/	trap '' TERM/" "$TMP/bin/wpa_supplicant"
kill -9 "$(cat "$TMP/there.pid")" 2>/dev/null || true
rm -f "$TMP/there.pid"
run absent wifi start "$TMP/wifi.conf" >/dev/null || true
count
run absent wifi stop || true
naps 8 "wifi stop, for a supplicant that ignores TERM,"
gone "wifi stop left a supplicant that ignores TERM running"
reset yes
rm -rf "$TMP/bt/hci0"
whole
run absent bt up || true
naps 9 "bt up without a controller"
reset yes
rm -rf "$TMP/net/wlan1"
whole
# The wait for wlan1 is short: counted from the last tool called before it, which always costs one.
make_fake ip "$TMP/ip.log" "case \"\$*\" in *'wlan0 up'*) : > \"$TMP/sleep.log\"; $REAL_SLEEP 0.5 ;; esac"
run absent link host >/dev/null || true
grep -q "wlan0 up" "$TMP/ip.log" || fail "link host did not raise wlan0"
naps 4 "link host without wlan1"

# Killed, or told to stop, while the supplicant is on its way: it is not left to come up later.
half() {
	reset yes
	real_supplicant
	# What it is before it goes to the background: no socket yet, and no number of its own.
	sed -i "s|^dir=|echo \$PPID > \"$TMP/asker\"; echo \$\$ > \"$TMP/half.pid\"; $REAL_SLEEP ${half_for:-13}\n&|" "$TMP/bin/wpa_supplicant"
	{ echo "ctrl_interface=$TMP/ctrl"; cat "$TMP/wifi.conf"; } > "$TMP/half.conf"
	make_fake wpa_cli "$TMP/cli.log" 'exit 1'
	# Before the script starts: a shell keeps the place of a program it already called.
	${half_sleep:-:}
	rm -f "$TMP/asker" "$TMP/half.pid"
	run absent "$@" > /dev/null 2>&1 &
	soon '[ -s "$TMP/half.pid" ]' || fail "$* never started a supplicant"
}
half_gone() {
	# Killed, it may take a moment to be gone. Left alone, it stays for longer than this.
	n=0
	while kill -0 "$(cat "$TMP/half.pid")" 2>/dev/null && [ "$n" -lt 20 ]; do n=$((n + 1)); sleep 0.1; done
	! kill -0 "$(cat "$TMP/half.pid")" 2>/dev/null || { fail "$1"; kill -9 "$(cat "$TMP/half.pid")"; }
}
for side in "host" "join 5180 02:11:22:33:44:55"; do
	half link $side
	kill -9 "$(cat "$TMP/asker")"
	run absent link down || true
	half_gone "link $side killed on its way left a supplicant link down did not find"
done
half wifi start "$TMP/half.conf"
kill -9 "$(cat "$TMP/asker")"
run absent wifi stop || true
half_gone "wifi start killed on its way left a supplicant wifi stop did not find"
half_sleep=whole half wifi start "$TMP/half.conf"
count
kill "$(cat "$TMP/asker")"
soon '! kill -0 "$(cat "$TMP/asker")" 2>/dev/null' || fail "wifi start told to stop still runs"
naps 8 "wifi start told to stop"
half_gone "wifi start told to stop left its supplicant"

# It goes to the background, and has another number, while it is asked to stop.
half_for=1 half wifi start "$TMP/half.conf"
make_fake wpa_cli "$TMP/cli.log" "until [ -s \"$TMP/there.pid\" ]; do sleep 0.1; done" 'exit 1'
kill -9 "$(cat "$TMP/asker")"
run absent wifi stop || true
[ -s "$TMP/there.pid" ] || fail "the supplicant did not go to the background while it was asked to stop"
gone "wifi stop left a supplicant that went to the background meanwhile"

# Told to stop while the radio is slow to come up: it does not come up later.
for slow in "ip wlan0?up" "rfkill unblock?wifi"; do
	reset yes
	make_fake ${slow% *} "$TMP/slow.log" \
		"case \"\$*\" in *${slow#* }*) echo \$\$ > \"$TMP/half.pid\"; echo \$PPID > \"$TMP/asker\"; sleep 6; : > \"$TMP/raised\" ;; esac"
	rm -f "$TMP/asker" "$TMP/raised"
	run absent wifi start "$TMP/wifi.conf" > /dev/null 2>&1 &
	soon '[ -s "$TMP/asker" ]' || fail "wifi start never called $slow"
	kill "$(cat "$TMP/asker")"
	soon '! kill -0 "$(cat "$TMP/asker")" 2>/dev/null' || fail "wifi start told to stop still waits for $slow"
	half_gone "wifi start told to stop left $slow at work"
	[ ! -e "$TMP/raised" ] || fail "$slow ended after wifi start was told to stop"
done

reset yes
run absent wifi start "$TMP/wifi.conf" >/dev/null
run absent wifi off && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "wifi off exited $rc"
grep -q terminate "$TMP/cli.log" || fail "wifi off left the supplicant running"
grep -q 'link set wlan0 down' "$TMP/ip.log" || fail "wifi off left wlan0 up"
grep -q 'block wifi' "$TMP/rfkill.log" || fail "wifi off did not block wifi"

reset yes
run absent bt up && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "bt up exited $rc"
grep -q 'unblock bluetooth' "$TMP/rfkill.log" || fail "bt up did not unblock bluetooth"
grep -q 'hci0 up' "$TMP/hciconfig.log" || fail "bt up did not raise hci0"
soon 'grep -q "ttyS1 rtk_h5" "$TMP/hciattach.log" 2>/dev/null' || fail "bt up did not attach the controller"

reset yes
run absent bt down && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "bt down exited $rc"
grep -q 'hci0 down' "$TMP/hciconfig.log" || fail "bt down did not lower hci0"
grep -q 'block bluetooth' "$TMP/rfkill.log" || fail "bt down did not block bluetooth"

# The invites and the headphones share the radio: the first to leave does not take it from the other.
for first in ble headset; do
	last=headset
	[ "$first" = ble ] || last=ble
	reset yes
	run absent bt up "$first" || fail "bt up $first failed"
	run absent bt up "$last" || fail "bt up $last failed"
	rm -f "$TMP/rfkill.log" "$TMP/hciconfig.log"
	run absent bt down "$first" || fail "bt down $first failed"
	! grep -q ' *block bluetooth' "$TMP/rfkill.log" 2> /dev/null || fail "$first took the radio from $last"
	! grep -q 'hci0 down' "$TMP/hciconfig.log" 2> /dev/null || fail "$first lowered hci0 under $last"
	run absent bt down "$last" || fail "bt down $last failed"
	grep -q '^block bluetooth' "$TMP/rfkill.log" || fail "nobody lowered the radio after $last"
done
run absent bt up other 2> /dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "bt up for another exited $rc, want 2"

reset yes
run absent link sideways 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "bad verb exited $rc, want 2"

if [ "$FAILS" -eq 0 ]; then
	echo "slotlink: all passed"
else
	echo "slotlink: $FAILS failed"
	exit 1
fi
