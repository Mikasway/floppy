#!/bin/sh
# console-tests.sh [-p PACKAGE] TEST [TEST...]: builds slot's test binaries for the console, runs
# them there, prints each one's result. Run from the repo, on the PC, cargo-zigbuild on PATH.
#
#   tools/lab/console-tests.sh in_game_menu quick_menu    slot's tests/in_game_menu.rs ...
#   tools/lab/console-tests.sh lib                        slot's own unit tests
#   tools/lab/console-tests.sh -p slot-ui board toast     another crate's tests
#
# Many of slot's tests drive the console's hardware and cut its Wi-Fi, so they run detached
# (setsid) and write Cache/t/out.txt. When they are done the script restarts slot: that ends a
# game a test left running and brings the Wi-Fi back. The PC waits for that, prints the results,
# then deletes Cache/t.
#
# CONSOLE=root@IP (required), KEY=~/.ssh/slot_lab, WAIT=seconds (default 900).
# KNOWN_HOSTS=file: check the console against this host-key file instead of ~/.ssh/known_hosts.
set -e
KEY=${KEY:-$HOME/.ssh/slot_lab}
WAIT=${WAIT:-900}
PKG=slot
if [ "$1" = "-p" ]; then PKG=$2; shift 2; fi
[ $# -gt 0 ] || { sed -n '2,15p' "$0"; exit 2; }
[ -n "$CONSOLE" ] || { echo "CONSOLE is not set: run with CONSOLE=root@<IP>, the console's address" >&2; exit 2; }
HK=${KNOWN_HOSTS:+-o StrictHostKeyChecking=yes -o UserKnownHostsFile=$KNOWN_HOSTS}
S="ssh -o ConnectTimeout=5 -o BatchMode=yes $HK -p 2222 -i $KEY $CONSOLE"
T=/mnt/sdcard/Cache/t
TARGET=aarch64-unknown-linux-gnu

feats=""
[ "$PKG" = slot ] && feats="--no-default-features --features device"
for t in "$@"; do
	case $t in lib) sel="$sel --lib" ;; *) sel="$sel --test $t" ;; esac
done

# The lib's unit tests need `cargo test --no-run`, which cargo-zigbuild has no word for: plain
# cargo, linking through zigbuild's own wrapper (made by the build of the integration tests).
list=$(mktemp)
if [ -n "$(echo "$sel" | sed 's/--lib//g' | tr -d ' ')" ]; then
	cargo zigbuild --target $TARGET.2.31 -p "$PKG" $feats $(echo "$sel" | sed 's/--lib//g') \
		--message-format=json 2>/dev/null >> "$list"
fi
case "$sel" in *--lib*)
	cc=$(ls -d "${LOCALAPPDATA:-$HOME/.cache}"/cargo-zigbuild/*/wrappers/*/zigcc-$TARGET.2.31-*.bat \
		"$HOME"/.cache/cargo-zigbuild/*/zigcc-$TARGET.2.31-*.sh 2>/dev/null | head -1)
	[ -n "$cc" ] || { echo "no zigbuild wrapper: build one integration test first"; exit 1; }
	ar=$(ls "$(dirname "$cc")"/ar* 2>/dev/null | head -1)
	CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$cc" CC_aarch64_unknown_linux_gnu="$cc" \
		CXX_aarch64_unknown_linux_gnu="$(echo "$cc" | sed 's/zigcc-/zigcxx-/')" \
		AR_aarch64_unknown_linux_gnu="${ar:-ar}" \
		cargo test --no-run --target $TARGET -p "$PKG" $feats --lib \
		--message-format=json 2>/dev/null >> "$list" ;;
esac
bins=$(python -c "
import json, sys
for l in open(sys.argv[1]):
    try: m = json.loads(l)
    except ValueError: continue
    if m.get('reason') == 'compiler-message' and m['message']['level'] == 'error':
        sys.stderr.write(m['message']['rendered'])
    if m.get('reason') == 'compiler-artifact' and m.get('executable') and m['profile']['test']:
        name = 'lib' if 'lib' in m['target']['kind'] else m['target']['name']
        print(name + '=' + m['executable'].replace('\\\\', '/'))
" "$list")
rm -f "$list"
[ -n "$bins" ] || { echo "nothing built"; exit 1; }

$S "rm -rf $T; mkdir -p $T"
names=""
for b in $bins; do
	name=${b%%=*}
	echo "copying $name"
	f=${b#*=}
	command -v cygpath >/dev/null && f=$(cygpath -u "$f")
	gzip -1 -c "$f" | $S "gunzip > $T/$name && chmod +x $T/$name"
	names="$names $name"
done
$S "cat > $T/run.sh" <<EOF
#!/bin/sh
cd $T
for b in$names; do
	echo "== \$b"
	timeout 600 ./\$b --test-threads=2 > \$b.log 2>&1
	grep -E "^test .* FAILED|test result|panicked at" -A3 \$b.log | grep -v "^slot: "
done > out.txt 2>&1
echo DONE >> out.txt
p=\$(ps | grep "System/slot\$" | grep -v grep | awk '{print \$1}')
[ -n "\$p" ] && kill \$p
EOF
$S "chmod +x $T/run.sh; (setsid $T/run.sh >/dev/null 2>&1 &)"
echo "running on the console (its Wi-Fi may drop until the tests are done)"

end=$(( $(date +%s) + WAIT ))
while [ "$(date +%s)" -lt "$end" ]; do
	if out=$($S "grep -q DONE $T/out.txt && cat $T/out.txt" 2>/dev/null); then
		echo "$out"
		$S "rm -rf $T" || true
		echo "$out" | grep -q "FAILED" && exit 1
		exit 0
	fi
	sleep 10
done
echo "no results after ${WAIT}s: $T/out.txt on the console"
exit 1
