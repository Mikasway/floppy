#!/bin/sh
# Floppy: PPSSPP saves, loads and fast-forwards on the keys picked in Floppy. Called by psp.sh
# before each launch: psp-shortcuts.sh SHORTCUTS CONTROLS MARK
#   SHORTCUTS  Config/shortcuts.txt, the player's shortcuts (missing: Floppy's defaults)
#   CONTROLS   PPSSPP's controls.ini
#   MARK       what Floppy mapped there last time, one line per shortcut
# Only the key Floppy put there itself is replaced: one the player changed, added or took out in
# PPSSPP's own settings stays as it is. A mark from before (one sentence) stood for the defaults.
#
# In controls.ini device 10 is the pad, ":" makes a combo and "," separates keys. A PSP has no L2/R2
# of its own. MENU opens PPSSPP's menu, so a shortcut with MENU cannot be mapped: that menu saves
# and loads too.
SHORTCUTS="$1"
KEYS="$2"
MARK="$3"
[ -r "$SHORTCUTS" ] || SHORTCUTS=/dev/null

want="$(awk '
	BEGIN {
		n = split("up 19 down 20 left 21 right 22 a 190 b 189 x 188 y 191 l1 193 r1 192 l2 4008 r2 4010 select 196 start 197", c, " ")
		for (i = 1; i < n; i += 2) code[c[i]] = "10-" c[i + 1]
		key["save_state"] = "10-196:10-192"
		key["load_state"] = "10-196:10-193"
		key["fast_forward"] = "10-4010"
	}
	{
		line = tolower($0)
		gsub(/[ \t\r]/, "", line)
		at = index(line, "=")
		name = substr(line, 1, at - 1)
		value = substr(line, at + 1)
		if (!at || !(name in key)) next
		plus = index(value, "+")
		first = substr(value, 1, plus - 1)
		second = substr(value, plus + 1)
		if (value == "none") key[name] = ""
		else if (!plus) { if (value in code) key[name] = code[value] }
		else if (!(second in code)) next
		else if (first == "menu") key[name] = ""
		else if (!(first in code)) next
		else if (first == second) key[name] = code[first]
		# SELECT, else START, is the one held first.
		else if (second == "select" || (second == "start" && first != "select"))
			key[name] = code[second] ":" code[first]
		else key[name] = code[first] ":" code[second]
	}
	END {
		print "Save State = " key["save_state"]
		print "Load State = " key["load_state"]
		print "Fast-forward = " key["fast_forward"]
	}
' "$SHORTCUTS")" || exit 1

had=""
if [ -e "$MARK" ]; then
	had="$(cat "$MARK")" || exit 1
	[ "$had" != "$want" ] || exit 0
	case "$had" in
	"Save State = "*) ;;
	*) had="Save State = 10-196:10-192
Load State = 10-196:10-193
Fast-forward = 10-4010" ;;
	esac
fi

new="$(WANT="$want" HAD="$had" awk '
	function read(text, into,   n, i, l, at) {
		n = split(text, l, "\n")
		for (i = 1; i <= n; i++) {
			at = index(l[i], " = ")
			if (at) into[substr(l[i], 1, at - 1)] = substr(l[i], at + 3)
		}
	}
	# keys, with old replaced by new. With no old, new is added.
	function swap(keys, old, new,   n, i, k, out, seen) {
		n = split(keys, k, ",")
		for (i = 1; i <= n; i++) {
			if (old != "" && k[i] == old) k[i] = new
			if (k[i] == "" || (k[i] == new && seen++)) continue
			out = out (out == "" ? "" : ",") k[i]
		}
		if (old == "" && new != "" && !seen) out = out (out == "" ? "" : ",") new
		return out
	}
	BEGIN { read(ENVIRON["WANT"], want); read(ENVIRON["HAD"], had) }
	{
		line[NR] = $0
		if (index($0, "[ControlMapping]")) section = NR
		at = index($0, " = ")
		name = substr($0, 1, at - 1)
		if (!at || !(name in want)) next
		found[name] = 1
		if (want[name] == had[name]) next
		value = substr($0, at + 3)
		sub(/\r$/, "", value)
		value = swap(value, had[name], want[name])
		line[NR] = name " = " value
		if (value == "") gone[NR] = 1
	}
	END {
		n = split("Save State,Load State,Fast-forward", names, ",")
		for (i = 1; i <= n; i++)
			if (!(names[i] in found) && had[names[i]] == "" && want[names[i]] != "")
				add = add names[i] " = " want[names[i]] "\n"
		for (i = 1; i <= NR; i++) {
			if (!(i in gone)) print line[i]
			if (i == section) printf "%s", add
		}
		if (!section && add != "") printf "[ControlMapping]\n%s", add
	}
' "$KEYS")" || exit 1

# save TEXT FILE: the file changes only once the new one is whole (a card can be full).
save() {
	rm -rf "$2.new"
	printf '%s\n' "$1" > "$2.new" && [ "$(cat "$2.new")" = "$1" ] && mv -f "$2.new" "$2" && return 0
	rm -f "$2.new"
	return 1
}
[ "$new" = "$(cat "$KEYS")" ] || save "$new" "$KEYS" || exit 1
save "$want" "$MARK" || exit 1
echo "controls: $(echo "$want" | tr '\n' ' '), as picked in Floppy"
