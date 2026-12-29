#!/bin/sh
set -eu

# Every part by default. Name some to run only those: base back faults cut-update cut-rollback cut-undo cut-again.
PARTS=" ${*:-base back faults cut-update cut-rollback cut-undo cut-again} "
part() {
	case "$PARTS" in *" $1 "*) ;; *) return 1 ;; esac
}

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/launch_frontend.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

setup() {
	rm -rf "$TMP/card" "$TMP/run"
	mkdir -p "$TMP/card/System" "$TMP/run"
	: > "$TMP/card/System/led.sh"
	: > "$TMP/card/System/lid.sh"
}

launch() {
	SLOT_ROOT="$TMP/card" AGS_RUN="$TMP/run" AGS_SPLASH="$TMP/splash" AGS_HOLD=0 \
		AGS_MV="${MV_FAKE:-mv}" AGS_SYNC="$TMP/sync" sh "$SCRIPT" 2>/dev/null || true
}

printf '#!/bin/sh\necho "$*" >> "%s"\n' "$TMP/splash.log" > "$TMP/splash"
chmod 755 "$TMP/splash"
printf '#!/bin/sh\necho sync >> "%s"\n' "$TMP/sync.log" > "$TMP/sync"
chmod 755 "$TMP/sync"

stage() {
	rm -f "$TMP/splash.log"
	mkdir -p "$TMP/card/System.new"
	cp "$SCRIPT" "$TMP/card/System/launch_frontend.sh"
	echo old > "$TMP/card/System/slot"
	cp "$SCRIPT" "$TMP/card/System.new/launch_frontend.sh"
	echo new > "$TMP/card/System.new/slot"
	: > "$TMP/card/System.new/led.sh"
	: > "$TMP/card/System.new/lid.sh"
}

manifest() {
	printf '%s\n' launch_frontend.sh slot led.sh lid.sh "$@" > "$TMP/card/System.new/.manifest"
}

fail() {
	echo "launch: $*" >&2
	exit 1
}

printf '#!/bin/sh\necho "$*" >> "%s"\n' "$TMP/slot.log" > "$TMP/loader"
chmod 755 "$TMP/loader"

logo_boot() {
	rm -f "$TMP/splash.log" "$TMP/slot.log"
	: > "$TMP/splash.log"
	: > "$TMP/slot.log"
	SLOT_ROOT="$TMP/card" AGS_RUN="$TMP/run" AGS_SPLASH="$TMP/splash" AGS_HOLD=0 \
		AGS_LOADER="$TMP/loader" AGS_SYNC="$TMP/sync" sh "$SCRIPT" 2>/dev/null || true
}

if part base; then
setup
mkdir -p "$TMP/card/Config" "$TMP/card/Cache"
echo mine > "$TMP/card/Config/bootlogo.bmp"
logo_boot
grep -q 'INSTALLING BOOT LOGO' "$TMP/splash.log" || fail "a new logo showed no pill"
grep -q -- '--install-bootlogo' "$TMP/slot.log" || fail "a new logo was not installed"
[ "$(grep -n -- '--install-bootlogo' "$TMP/slot.log" | cut -d: -f1)" = 1 ] || fail "slot started before the logo installed"

cp "$TMP/card/Config/bootlogo.bmp" "$TMP/card/Cache/bootlogo.installed"
logo_boot
[ ! -s "$TMP/splash.log" ] || fail "an installed logo showed a pill: $(cat "$TMP/splash.log")"
! grep -q -- '--install-bootlogo' "$TMP/slot.log" || fail "an installed logo was installed again"

rm "$TMP/card/Config/bootlogo.bmp"
echo shipped > "$TMP/card/System/bootlogo.bmp"
logo_boot
grep -q 'INSTALLING BOOT LOGO' "$TMP/splash.log" || fail "going back to the slot logo showed no pill"

setup
logo_boot
[ ! -s "$TMP/splash.log" ] || fail "a card with no logo showed a pill"
! grep -q -- '--install-bootlogo' "$TMP/slot.log" || fail "a card with no logo ran the install"

setup
echo "old run" > "$TMP/card/slot.log"
echo "older run" > "$TMP/card/slot.log.1"
echo "12:00:00 exec" > "$TMP/card/slot-session.log"
echo "alarm" > "$TMP/card/slot-card.log"
echo "boot" > "$TMP/card/ags-shutdown-trace.log"
echo "keys" > "$TMP/card/input-trace.log"
mkdir -p "$TMP/card/crash"
echo "pid=1" > "$TMP/card/crash/cores.log"
launch
for f in slot.log slot.log.1 slot-session.log slot-card.log ags-shutdown-trace.log input-trace.log crash; do
	[ ! -e "$TMP/card/$f" ] || fail "$f was left at the root of the card"
done
[ "$(cat "$TMP/card/Logs/slot.log.1")" = "old run" ] || fail "the last run's log was not kept"
[ "$(cat "$TMP/card/Logs/slot-card.log")" = "alarm" ] || fail "slot-card.log did not move"
[ "$(cat "$TMP/card/Logs/ags-shutdown-trace.log")" = "boot" ] || fail "the shutdown trace did not move"
[ "$(cat "$TMP/card/Logs/input-trace.log")" = "keys" ] || fail "the input trace did not move"
[ "$(cat "$TMP/card/Logs/crash/cores.log")" = "pid=1" ] || fail "crash/ did not move"
[ "$(head -1 "$TMP/card/Logs/slot-session.log")" = "12:00:00 exec" ] || fail "the session log lost its history"
tail -1 "$TMP/card/Logs/slot-session.log" | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{8} exec ' \
	|| fail "the session line has no date: $(tail -1 "$TMP/card/Logs/slot-session.log")"

setup
mkdir -p "$TMP/card/Logs"
echo "this run" > "$TMP/card/Logs/slot.log"
launch
[ "$(cat "$TMP/card/Logs/slot.log.1")" = "this run" ] || fail "slot.log did not rotate"

setup
mkdir -p "$TMP/card/Logs"
head -c 70000 /dev/zero | tr '\0' 'x' > "$TMP/card/Logs/slot-session.log"
launch
[ "$(wc -c < "$TMP/card/Logs/slot-session.log.1")" -eq 70000 ] || fail "a full session log did not rotate"
[ "$(grep -c . "$TMP/card/Logs/slot-session.log")" = "1" ] || fail "the new session log did not start fresh"

setup
mkdir -p "$TMP/card/Logs"
head -c 1000 /dev/zero | tr '\0' 'x' > "$TMP/card/Logs/slot-session.log"
launch
[ ! -e "$TMP/card/Logs/slot-session.log.1" ] || fail "a small session log rotated"

setup
printf 'echo "$*" >> "%s"\n' "$TMP/link.log" > "$TMP/card/System/slotlink.sh"
launch
[ ! -e "$TMP/link.log" ] || fail "tore down a link no earlier run left up"
: > "$TMP/run/slotlink.session"
launch
[ "$(cat "$TMP/link.log" 2>/dev/null)" = "link down" ] || fail "a link left up by a crashed run was not torn down"

setup
stage
echo stale > "$TMP/card/System/stale.txt"
mkdir -p "$TMP/card/System.new/bezels"
echo png > "$TMP/card/System.new/bezels/640x480.png"
manifest bezels/640x480.png
launch
[ "$(cat "$TMP/card/System/slot")" = new ] || fail "a complete staging folder did not replace slot"
[ -f "$TMP/card/System/bezels/640x480.png" ] || fail "a nested file was not moved into System"
[ ! -e "$TMP/card/System/stale.txt" ] || fail "a file the release does not ship was kept"
[ ! -e "$TMP/card/System.new" ] || fail "System.new was left behind"
grep -q "UPDATING SLOT" "$TMP/splash.log" 2>/dev/null || fail "no UPDATING SLOT toast"
grep -q "UPDATE COMPLETE" "$TMP/splash.log" 2>/dev/null || fail "no UPDATE COMPLETE toast"
[ "$(grep -c sync "$TMP/sync.log" 2>/dev/null)" -ge 2 ] || fail "the swap did not sync before and after clearing System.new"

setup
stage
launch
[ "$(cat "$TMP/card/System/slot")" = old ] || fail "a staging folder without a manifest was applied"
[ ! -e "$TMP/card/System.new" ] || fail "a staging folder without a manifest was kept"
[ ! -s "$TMP/splash.log" ] || fail "a discarded staging folder showed a toast"

setup
stage
echo new > "$TMP/card/System/a.txt"
echo new > "$TMP/card/System.new/b.txt"
echo old > "$TMP/card/System/b.txt"
manifest a.txt b.txt
launch
[ "$(cat "$TMP/card/System/a.txt")" = new ] || fail "a file moved before the power cut was lost"
[ "$(cat "$TMP/card/System/b.txt")" = new ] || fail "a half-applied swap did not finish"
[ "$(cat "$TMP/card/System/slot")" = new ] || fail "a half-applied swap did not replace slot"
[ ! -e "$TMP/card/System.new" ] || fail "System.new was left after finishing a swap"

setup
stage
manifest
{
	echo '#!/bin/sh'
	echo "[ -f \"\$SLOT_ROOT/System/launch_frontend.sh\" ] || echo missing >> \"$TMP/mv.log\""
	echo 'exec mv "$@"'
} > "$TMP/mv"
chmod 755 "$TMP/mv"
MV_FAKE="$TMP/mv" launch
[ ! -s "$TMP/mv.log" ] || fail "System/launch_frontend.sh was missing during the swap"
[ "$(cat "$TMP/card/System/slot")" = new ] || fail "the swap through a logging mv did not finish"

setup
stage
manifest
{
	echo '#!/bin/sh'
	echo 'case "$*" in *System.new/slot*) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv"
chmod 755 "$TMP/mv"
MV_FAKE="$TMP/mv" launch
grep -q "UPDATE FAILED" "$TMP/splash.log" 2>/dev/null || fail "a failed move showed no UPDATE FAILED toast"
[ ! -e "$TMP/card/System.new" ] || fail "a failed swap left a half-used staging folder"
[ ! -e "$TMP/card/System.prev" ] || fail "a failed swap left the copy it put back"
[ "$(cat "$TMP/card/System/slot")" = old ] || fail "a failed swap changed slot"
tail -1 "$TMP/card/Logs/slot-session.log" | grep -q "exec $TMP/card/System/slot" \
	|| fail "a failed swap did not go on to start slot"

setup
rm -f "$TMP/link.log"
printf 'echo "$*" >> "%s"\n' "$TMP/link.log" > "$TMP/card/System/slotlink.sh"
launch
[ ! -e "$TMP/link.log" ] || fail "tore down WiFi no earlier run left up"
: > "$TMP/run/slotwifi.on"
launch
grep -qx "wifi stop" "$TMP/link.log" 2>/dev/null || fail "WiFi left up by a crashed run was not torn down"

# What is torn down may hang with the driver: slot starts all the same.
printf '#!/bin/sh\ncase "$*" in *"flush dev wlan0"*) : > "%s"; exec sleep 30 ;; esac\n' "$TMP/flushed" > "$TMP/ip"
chmod 755 "$TMP/ip"
for mark in slotwifi.on slotlink.session; do
	setup
	cp "$HERE/System/slotlink.sh" "$TMP/card/System/"
	rm -f "$TMP/flushed"
	: > "$TMP/run/slotwifi.on"
	: > "$TMP/run/$mark"
	begun=$(date +%s)
	AGS_IP="$TMP/ip" AGS_WPA_CLI=false AGS_RFKILL=true AGS_CTRL_DIR="$TMP/ctrl" launch
	took=$(($(date +%s) - begun))
	[ -e "$TMP/flushed" ] || fail "the address left with $mark was not emptied"
	[ "$took" -lt 25 ] || fail "slot started after ${took}s with $mark: it waited for a driver that hangs"
	tail -1 "$TMP/card/Logs/slot-session.log" | grep -q "exec $TMP/card/System/slot" \
		|| fail "slot was not started after a driver that hangs"
done

setup
mkdir -p "$TMP/card/System/external"
printf 'echo "$1|$SLOT_GAME_FILTER|$SLOT_TZ" > "%s"\n' "$TMP/psp.got" > "$TMP/card/System/external/psp.sh"
printf 'psp\n/mnt/sdcard/Games/PSP/A Game (Europe).iso\nlcd1x\n<+01>-1\n' > "$TMP/run/slot-external"
launch
[ "$(cat "$TMP/psp.got" 2>/dev/null)" = "/mnt/sdcard/Games/PSP/A Game (Europe).iso|lcd1x|<+01>-1" ] \
	|| fail "a PSP game slot handed over was not run"
[ ! -e "$TMP/run/slot-external" ] || fail "the hand-over note was left to run again"
tail -1 "$TMP/card/Logs/slot-session.log" | grep -q "exec $TMP/card/System/slot" \
	|| fail "slot was not started again after the PSP game"

setup
rm -f "$TMP/psp.got"
printf '../evil\n/x\n' > "$TMP/run/slot-external"
launch
[ ! -e "$TMP/run/slot-external" ] || fail "an odd hand-over note was kept"
fi

# --- The version before an update, kept aside until the new one has proved itself. ---

# slot, faked: each start is noted; the version "good" runs long enough to confirm itself.
{
	echo '#!/bin/sh'
	echo 'v="$(cat "$1" 2>/dev/null)"'
	echo "echo \"\$v\" >> \"$TMP/started\""
	echo 'echo "log of $v"'
	echo "[ \"\$v\" = good ] && rm -f \"$TMP/card/System.prev/trial\""
	echo 'exit 0'
} > "$TMP/slot-fake"
# The power goes at the CUTth call: the script dies there, and nothing after it runs.
for tool in mv sync; do
	{
		echo '#!/bin/sh'
		echo "[ ! -e \"$TMP/dark\" ] || exit 1"
		echo "n=\$((\$(cat \"$TMP/calls\") + 1)); echo \$n > \"$TMP/calls\""
		echo "if [ \$n = \"\$(cat \"$TMP/cut\")\" ]; then echo > \"$TMP/dark\"; kill -9 \"\$(cat \"$TMP/pid\")\" \$PPID; exit 1; fi"
		[ "$tool" = sync ] || echo "case \"\$*\" in *\$(cat \"$TMP/stuck\" 2>/dev/null || echo nothing-is-stuck)*) exit 1 ;; esac"
		[ "$tool" = sync ] || echo 'exec mv "$@"'
	} > "$TMP/cut-$tool"
done
chmod 755 "$TMP/slot-fake" "$TMP/cut-mv" "$TMP/cut-sync"

start() {
	PATH="${BIN_FAKE:+$BIN_FAKE:}$PATH" \
		SLOT_ROOT="$TMP/card" AGS_RUN="$TMP/run" AGS_SPLASH="$TMP/splash" AGS_HOLD=0 AGS_LOADER="$TMP/slot-fake" \
		AGS_MV="${MV_FAKE:-mv}" AGS_SYNC="${SYNC_FAKE:-$TMP/sync}" \
		sh -c 'echo $$ > "$1"; exec "$2" "$3"' - "$TMP/pid" "${TEST_SH:-sh}" "$TMP/card/System/launch_frontend.sh" \
		> /dev/null 2>&1 || true
}

cut_start() {
	echo 0 > "$TMP/calls"
	echo "$1" > "$TMP/cut"
	rm -f "$TMP/dark"
	MV_FAKE="$TMP/cut-mv" SYNC_FAKE="$TMP/cut-sync" start 2>/dev/null
	[ -e "$TMP/dark" ]
}

# $1: what the new slot is, good or bad. Version 1.0.0 is on the card, 2.0.0 is staged.
offer() {
	setup
	rm -f "$TMP/splash.log" "$TMP/started"
	cp "$SCRIPT" "$TMP/card/System/launch_frontend.sh"
	echo '# from 1.0.0' >> "$TMP/card/System/launch_frontend.sh"
	echo old > "$TMP/card/System/slot"
	mkdir -p "$TMP/card/System/gone" "$TMP/card/System.new/fresh"
	echo gone > "$TMP/card/System/gone/a file.txt"
	echo one > "$TMP/card/System/both.txt"
	cp "$SCRIPT" "$TMP/card/System.new/launch_frontend.sh"
	echo "$1" > "$TMP/card/System.new/slot"
	echo two > "$TMP/card/System.new/both.txt"
	echo fresh > "$TMP/card/System.new/fresh/b.txt"
	echo > "$TMP/card/System.new/led.sh"
	echo > "$TMP/card/System.new/lid.sh"
	echo $$ | tee "$TMP/run/slot-led.pid" > "$TMP/run/slot-lid.pid"
	printf '1.0.0\n2.0.0\n' > "$TMP/card/System.new/.versions"
	manifest both.txt fresh/b.txt
}

session() { cat "$TMP/card/Logs/slot-session.log" 2>/dev/null; }

is_old() {
	[ "$(cat "$TMP/card/System/slot")" = old ] || fail "$1: slot is not the old one"
	grep -q '^# from 1.0.0' "$TMP/card/System/launch_frontend.sh" || fail "$1: the old launcher is not back"
	[ "$(cat "$TMP/card/System/both.txt")" = one ] || fail "$1: a replaced file is not back"
	[ "$(cat "$TMP/card/System/gone/a file.txt")" = gone ] || fail "$1: a file the update dropped is not back"
	[ ! -e "$TMP/card/System/fresh" ] || fail "$1: a file only the bad version had is still there"
	[ ! -e "$TMP/card/System.prev/trial" ] || fail "$1: a trial was left behind"
	[ -z "$(find "$TMP/card/System.prev" -path "*/files/*" -type f 2>/dev/null)" ] || fail "$1: part of the copy was left behind"
}

is_new() {
	[ "$(cat "$TMP/card/System/slot")" = "$2" ] || fail "$1: slot is not the new one"
	! grep -q '^# from 1.0.0' "$TMP/card/System/launch_frontend.sh" || fail "$1: the launcher is not the new one"
	[ "$(cat "$TMP/card/System/both.txt")" = two ] || fail "$1: a file was not replaced"
	[ "$(cat "$TMP/card/System/fresh/b.txt")" = fresh ] || fail "$1: a new file is missing"
	[ ! -e "$TMP/card/System/gone" ] || fail "$1: a dropped file is still there"
	[ ! -e "$TMP/card/System.new" ] || fail "$1: the staging folder is still there"
}

if part back; then
offer bad
start
is_new "a bad update" bad
[ -f "$TMP/card/System.prev/trial" ] || fail "an update left no trial to pass"
grep -q "applying update 1.0.0 -> 2.0.0" "$TMP/card/Logs/slot-session.log" || fail "the log does not say which update"
grep -q "update applied: 2.0.0" "$TMP/card/Logs/slot-session.log" || fail "the log does not say what was applied"
start
start
is_new "three failed starts" bad
[ "$(grep -c bad "$TMP/started")" = 3 ] || fail "the new version did not get three starts: $(cat "$TMP/started")"
start
is_old "a rollback"
[ "$(tail -1 "$TMP/started")" = old ] || fail "the old slot was not started after the rollback"
[ "$(cat "$TMP/card/Config/update-rejected")" = 2.0.0 ] || fail "the bad version was not set aside"
grep -q "2.0.0 did not start in 3 tries, back to 1.0.0" "$TMP/card/Logs/slot-session.log" || fail "the log does not say why it went back"
grep -q "RESTORING LAST VERSION" "$TMP/splash.log" || fail "the rollback showed nothing"
[ "$(cat "$TMP/card/Logs/slot-update.log")" = "log of bad" ] || fail "the log of the first failed start was lost"
start
is_old "the start after a rollback"

offer good
start
start; start; start; start
is_new "a good update" good
[ ! -e "$TMP/card/Config/update-rejected" ] || fail "a good version was set aside"
[ "$(cat "$TMP/card/System.prev/files/slot")" = old ] || fail "the copy was not kept after a good update"
[ ! -e "$TMP/card/Logs/slot-update.log" ] || fail "a good update left a failure log"
fi

# The power cut at every move and every sync of an update, then of a rollback.
# The trial is set to its last start by hand: "back" checks the counting.
spent() { echo 3 > "$TMP/card/System.prev/trial"; }

if part cut-update; then
n=1
while offer bad; cut_start $n; do
	[ -f "$TMP/card/System/launch_frontend.sh" ] || fail "cut $n: BaseOS has no launcher to start"
	start
	is_new "an update cut at $n" bad
	[ "$(cat "$TMP/started")" = bad ] || fail "an update cut at $n: the new slot was not started"
	spent
	start
	is_old "an update cut at $n, then rolled back"
	n=$((n + 1))
done
is_new "an update that was not cut" bad
[ $n -gt 12 ] || fail "only $n cuts were tried in an update"
echo "launch: an update survives a cut at each of $((n - 1)) moves and syncs"
fi

if part cut-rollback; then
n=1
while offer bad; start; spent; cut_start $n; do
	[ -f "$TMP/card/System/launch_frontend.sh" ] || fail "rollback cut $n: BaseOS has no launcher to start"
	start
	is_old "a rollback cut at $n"
	[ "$(tail -1 "$TMP/started")" = old ] || fail "rollback cut $n: the old slot was not started"
	[ "$(cat "$TMP/card/Config/update-rejected")" = 2.0.0 ] || fail "rollback cut $n: the bad version was not set aside"
	n=$((n + 1))
done
is_old "a rollback that was not cut"
[ $n -gt 8 ] || fail "only $n cuts were tried in a rollback"
echo "launch: a rollback survives a cut at each of $((n - 1)) moves and syncs"
fi

# 2.0.0 never started, its rollback is stuck on one file, and 3.0.0, just as bad, is staged.
{
	echo '#!/bin/sh'
	echo 'case "$*" in *System.prev/files/both.txt*System/both.txt) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv-stuck"
chmod 755 "$TMP/mv-stuck"
stuck_then_bad() {
	offer bad
	start
	echo 3 > "$TMP/card/System.prev/trial"
	# gone/ comes before both.txt in the list: it is given back before the rollback stops.
	printf 'gone/a file.txt\nboth.txt\nled.sh\nlid.sh\nslot\nlaunch_frontend.sh\n' > "$TMP/card/System.prev/manifest"
	MV_FAKE="$TMP/mv-stuck" start
	[ "$(cat "$TMP/card/System.prev/trial")" = back ] || fail "the rollback was not stuck"
	mkdir -p "$TMP/card/System.new"
	cp "$SCRIPT" "$TMP/card/System.new/launch_frontend.sh"
	echo bad3 > "$TMP/card/System.new/slot"
	echo three > "$TMP/card/System.new/both.txt"
	printf '2.0.0\n3.0.0\n' > "$TMP/card/System.new/.versions"
	printf 'slot\nlaunch_frontend.sh\nboth.txt\n' > "$TMP/card/System.new/.manifest"
}
if part cut-again; then
n=1
while
	stuck_then_bad
	echo "System.prev/files/both.txt $TMP/card/System/both.txt" > "$TMP/stuck"
	cut_start $n
do
	rm "$TMP/stuck"
	start
	[ "$(tail -1 "$TMP/started")" = bad3 ] || fail "again cut $n: 3.0.0 was thrown away"
	spent
	start
	is_old "a second bad update cut at $n"
	n=$((n + 1))
done
rm "$TMP/stuck"
[ $n -gt 12 ] || fail "only $n cuts were tried in a second update"
echo "launch: a second update survives a cut at each of $((n - 1)) moves and syncs"
fi

# A move that fails, then the power cut while the old version is put back.
if part cut-undo; then
echo System.new/slot > "$TMP/stuck"
n=1
while offer bad; cut_start $n; do
	[ -f "$TMP/card/System/launch_frontend.sh" ] || fail "undo cut $n: BaseOS has no launcher to start"
	rm "$TMP/stuck"
	start
	case "$(cat "$TMP/card/System/slot")" in
	old) is_old "an undo cut at $n" ;;
	*) is_new "an undo cut at $n, finished" bad ;;
	esac
	echo System.new/slot > "$TMP/stuck"
	n=$((n + 1))
done
is_old "an undo that was not cut"
rm "$TMP/stuck"
[ $n -gt 12 ] || fail "only $n cuts were tried in an undo"
echo "launch: an undo survives a cut at each of $((n - 1)) moves and syncs"
fi

if part faults; then
# No room for the copy (nothing can be made at System.prev): the update goes on without it.
offer bad
{
	echo '#!/bin/sh'
	echo 'case "$*" in *System.prev*) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv"
MV_FAKE="$TMP/mv" start
is_new "no room for the copy" bad
[ ! -e "$TMP/card/System.prev" ] || fail "half a copy was kept"
session | grep -q "without a copy" || fail "the log does not say there is no copy"
start; start; start; start
is_new "no copy to go back to" bad

# An unreadable trial starts counting again.
offer bad
start
printf '\001x9' > "$TMP/card/System.prev/trial"
start
is_new "an unreadable trial" bad
[ "$(cat "$TMP/card/System.prev/trial")" = 1 ] || fail "an unreadable trial did not start again"
: > "$TMP/card/System.prev/trial"
start; start; start; start
is_old "a trial that was empty once"

# A copy that is missing a file, its list, or everything: stay on the version in place.
for hurt in files/both.txt files/slot files/launch_frontend.sh manifest; do
	offer bad
	start; start; start
	rm "$TMP/card/System.prev/$hurt"
	start; start
	is_new "a copy without $hurt" bad
	[ "$(tail -1 "$TMP/started")" = bad ] || fail "a copy without $hurt: slot was not started"
	session | grep -q "copy is not whole" || fail "a copy without $hurt: the log does not say so"
done
offer bad
start; start; start
: > "$TMP/card/System.prev/files/slot"
start
is_new "a copy with an empty slot" bad
offer bad
start; start; start
rm -r "$TMP/card/System.prev"
start
is_new "no copy at all" bad

# A move that fails halfway: the old version is put back whole and started.
offer bad
{
	echo '#!/bin/sh'
	echo 'case "$*" in *System.new/slot*) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv"
MV_FAKE="$TMP/mv" start
is_old "a failed move"
[ "$(cat "$TMP/started")" = old ] || fail "a failed move left no slot to start"
[ ! -e "$TMP/card/Config/update-rejected" ] || fail "an update that was never started was set aside"
start
is_old "the start after a failed move"

# The same with no copy: the staging folder waits, and the next start finishes.
offer bad
{
	echo '#!/bin/sh'
	echo 'case "$*" in *System.new/slot* | *System.prev*) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv"
MV_FAKE="$TMP/mv" start
[ "$(cat "$TMP/started")" = old ] || fail "a failed move with no copy left no slot to start"
start
is_new "an update finished on the second start" bad

# A card that lists only part of System: no copy, and slot and its launcher are never swept away.
mkdir -p "$TMP/bin"
{
	echo '#!/bin/sh'
	echo 'case "$*" in *-empty*) exit 0 ;; esac'
	echo 'echo ./led.sh; echo ./lid.sh; exit 1'
} > "$TMP/bin/find"
chmod 755 "$TMP/bin/find"
offer bad
BIN_FAKE="$TMP/bin" start
[ "$(cat "$TMP/started")" = bad ] || fail "a card that lists badly stopped the update"
[ ! -e "$TMP/card/System.prev" ] || fail "a partial list was taken for a copy"
offer bad
start; start; start
printf 'led.sh\nlid.sh\n' > "$TMP/card/System.prev/manifest"
start
is_new "a copy with a partial list" bad
offer bad
start; start; start
echo back > "$TMP/card/System.prev/trial"
printf 'both.txt\n' > "$TMP/card/System.prev/manifest"
start
[ -s "$TMP/card/System/slot" ] && [ -s "$TMP/card/System/launch_frontend.sh" ] \
	|| fail "a rollback with a partial list swept slot away"

# A copy from before that will not go away is not taken for the new one.
{
	echo '#!/bin/sh'
	echo 'case "$*" in "-rf "*System.prev) exit 1 ;; esac'
	echo "exec $(command -v rm) \"\$@\""
} > "$TMP/bin/rm"
chmod 755 "$TMP/bin/rm"
"$(command -v rm)" "$TMP/bin/find"
offer bad
mkdir -p "$TMP/card/System.prev/files"
echo ancient > "$TMP/card/System.prev/files/slot"
echo 3 > "$TMP/card/System.prev/trial"
BIN_FAKE="$TMP/bin" start
start
is_new "an old copy that will not go away" bad

# An empty manifest, or a launcher sh cannot read, is no update.
offer bad
: > "$TMP/card/System.new/.manifest"
start
is_old "an empty manifest"
offer bad
echo 'if then' > "$TMP/card/System.new/launch_frontend.sh"
start
is_old "a broken launcher"
[ "$(cat "$TMP/started")" = old ] || fail "a broken launcher: slot was not started"
session | grep -q "launcher is broken" || fail "a broken launcher: the log does not say so"

# A rollback that cannot move a file still starts slot, and tries again.
offer bad
start; start; start
{
	echo '#!/bin/sh'
	echo 'case "$*" in *files/both.txt*) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv"
MV_FAKE="$TMP/mv" start
[ "$(tail -1 "$TMP/started")" = bad ] || fail "a failed rollback started nothing"
start
is_old "a rollback on its second try"

# A rollback that never works does not eat the next update.
offer bad
start; start; start
MV_FAKE="$TMP/mv" start
[ "$(cat "$TMP/card/System.prev/trial")" = back ] || fail "a stuck rollback forgot where it was"
mkdir -p "$TMP/card/System.new"
cp "$SCRIPT" "$TMP/card/System.new/launch_frontend.sh"
echo good > "$TMP/card/System.new/slot"
echo two > "$TMP/card/System.new/both.txt"
printf '1.0.0\n3.0.0\n' > "$TMP/card/System.new/.versions"
printf 'slot\nlaunch_frontend.sh\nboth.txt\n' > "$TMP/card/System.new/.manifest"
{
	echo '#!/bin/sh'
	echo 'case "$*" in *System.prev/files/both.txt*System/both.txt) exit 1 ;; esac'
	echo 'exec mv "$@"'
} > "$TMP/mv"
MV_FAKE="$TMP/mv" start
[ "$(cat "$TMP/card/System/slot")" = good ] || fail "a stuck rollback threw the next update away"

# The same with a next update that is bad too: the copy it leaves behind is still 1.0.0, whole.
stuck_then_bad
cp "$TMP/mv-stuck" "$TMP/mv"
MV_FAKE="$TMP/mv" start
[ "$(cat "$TMP/card/System/slot")" = bad3 ] || fail "a stuck rollback threw a bad next update away"
[ "$(cat "$TMP/card/System.prev/files/slot")" = old ] || fail "the good copy was given up for a half-restored one"
[ "$(cat "$TMP/card/System.prev/files/both.txt")" = one ] || fail "the good copy lost a file"
[ "$(cat "$TMP/card/System.prev/files/gone/a file.txt")" = gone ] || fail "a file already given back was not kept again"
grep -q '^# from 1.0.0' "$TMP/card/System.prev/files/launch_frontend.sh" || fail "the good copy lost its launcher"
start; start; start
is_old "two bad updates in a row"
[ "$(cat "$TMP/card/Config/update-rejected")" = 3.0.0 ] || fail "the second bad version was not set aside"

# A launcher found broken when a cut update goes on: back to the old version, by the good launcher.
offer bad
echo 9 > "$TMP/cut"
cut_start 9 || fail "the update was not cut"
[ -f "$TMP/card/System.new/.saving" ] && [ -f "$TMP/card/System.new/launch_frontend.sh" ] || fail "the cut came at the wrong moment"
echo 'if then' > "$TMP/card/System.new/launch_frontend.sh"
start
is_old "a launcher broken by a cut"
[ "$(tail -1 "$TMP/started")" = old ] || fail "a launcher broken by a cut: slot was not started"

# An update made by hand, with no versions in it.
offer bad
rm "$TMP/card/System.new/.versions"
start; start; start; start
is_old "an update with no version"
[ ! -e "$TMP/card/Config/update-rejected" ] || fail "an unknown version was set aside"
fi

echo "launch: all passed"
