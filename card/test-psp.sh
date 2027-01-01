#!/bin/sh
set -eu

# psp.sh points PPSSPP's memory stick at the card with a symbolic link. Git for Windows makes a
# copy where `ln -s` is asked for a link unless it is told to make real ones; every other system
# ignores this variable. Where Windows does not let this user make links, `ln` fails and so does
# the test, out loud.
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
VENDOR="$TMP/vendor/deep/ppsspp"
XDGH="$TMP/run/slot-ppsspp"

fail() {
	echo "psp: $*" >&2
	exit 1
}

# A card with a stand-in PPSSPP that does what Floppy's build does: it reads its settings and
# writes its saves under $XDG_CONFIG_HOME/ppsspp/PSP, never under /mnt/vendor.
setup() {
	rm -rf "$TMP/card" "$TMP/vendor" "$TMP/run"
	mkdir -p "$CARD/System/external" "$CARD/System/PPSSPP/lib" "$CARD/System/PPSSPP/PSP/SYSTEM"
	cp "$HERE/System/external/"*.sh "$CARD/System/external/"
	cp -R "$HERE/System/external/ppsspp-shaders" "$CARD/System/external/"
	printf '[General]\nshipped\n' > "$CARD/System/PPSSPP/PSP/SYSTEM/ppsspp.ini"
	echo shipped > "$CARD/System/PPSSPP/PSP/SYSTEM/controls.ini"
	printf '#!/bin/sh\nshift 2\nexec sh "$@"\n' > "$CARD/System/PPSSPP/lib/ld-linux-aarch64.so.1"
	cat > "$CARD/System/PPSSPP/PPSSPPSDL" <<EOF
cat "\$XDG_CONFIG_HOME/ppsspp/PSP/SYSTEM/ppsspp.ini" > "$TMP/read.ini"
echo "\$FLOPPY_APPEARANCE \$FLOPPY_BATTERY \$FLOPPY_CLOCK_24H \$TZ|\$FLOPPY_GAME_PICTURE" > "$TMP/look"
echo "\$FLOPPY_PSP_RESUME_STATE" > "$TMP/resume-state"
echo "\$FLOPPY_HARDCORE|\$(cat "\$FLOPPY_ACHIEVEMENTS" 2> /dev/null)" > "$TMP/achievements"
mkdir -p "\$XDG_CONFIG_HOME/ppsspp/PSP/SAVEDATA/ULES01367"
[ -e "$TMP/idle" ] || echo "\$1" > "\$XDG_CONFIG_HOME/ppsspp/PSP/SAVEDATA/ULES01367/DATA.BIN"
# As Floppy's build does in hardcore with resume on: the state to resume from goes, unread.
[ "\$FLOPPY_PSP_RESUME_STATE|\$FLOPPY_HARDCORE" != "1|1" ] \\
	|| rm -f "\$XDG_CONFIG_HOME/ppsspp/PSP/PPSSPP_STATE/ULES01367_1.00.floppy-resume.ppst"
EOF
}

play() {
	AGS_PPSSPP_STICK="$VENDOR" AGS_PPSSPP_XDG="$XDGH" AGS_UDEV_DATA="$TMP/udev" AGS_NO_LAB="${LAB-1}" AGS_SYNC="${SYNC:-true}" sh "$CARD/System/external/psp.sh" "/games/A Game.iso" \
		> "$TMP/out.log" 2>&1 || fail "psp.sh failed: $(cat "$TMP/out.log")"
}

setup
play
[ -L "$XDGH/ppsspp/PSP" ] || fail "the memory stick was not pointed at the card"
[ -e /run/udev/control ] || [ -d "$TMP/udev" ] || fail "the console's own input entries were written, not the test's"
grep -qx shipped "$TMP/read.ini" || fail "PPSSPP did not read the settings shipped on the card"
grep -qx "PauseMenuExitsEmulator = True" "$TMP/read.ini" || fail "PPSSPP's menu does not quit back to slot"
grep -qx '0' "$TMP/resume-state" || fail "state resume was enabled by default"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/ULES01367/DATA.BIN" 2>/dev/null)" = "/games/A Game.iso" ] \
	|| fail "the save did not land in Saves/PSP on the card"
[ -d "$CARD/Saves/PSP/PPSSPP_STATE" ] || fail "no PPSSPP_STATE folder for the states"

# PPSSPP writes its ini back with a UTF-8 BOM before [General].
printf '\357\273\277[General]\nPauseMenuExitsEmulator = False\nmine\n' > "$CARD/Saves/PSP/SYSTEM/ppsspp.ini"
play
play
grep -qx mine "$TMP/read.ini" || fail "the player's settings were overwritten by the shipped ones"
[ "$(grep -c PauseMenuExitsEmulator "$TMP/read.ini")" = 1 ] \
	|| fail "PauseMenuExitsEmulator was not set once: $(cat "$TMP/read.ini")"
grep -qx "PauseMenuExitsEmulator = True" "$TMP/read.ini" || fail "PauseMenuExitsEmulator was left off"
[ -L "$XDGH/ppsspp/PSP" ] || fail "a second run broke the link"

mkdir -p "$CARD/Config"
# The menu follows Floppy's look, and its slot shows the game slot left a picture of.
printf 'appearance=light\nbattery_display=icon\nclock_24h=0\n' > "$CARD/Config/slot.state"
echo png > "$TMP/run/slot-game.png"
SLOT_TZ='<+01>-1' SLOT_RUN="$TMP/run" play
[ "$(cat "$TMP/look")" = "light icon 0 <+01>-1|$TMP/run/slot-game.png" ] || fail "PPSSPP was told '$(cat "$TMP/look")'"
rm -f "$CARD/Config/slot.state" "$TMP/run/slot-game.png"
TZ=UTC0 SLOT_RUN="$TMP/run" play
[ "$(cat "$TMP/look")" = "   UTC0|" ] || fail "without settings PPSSPP was told '$(cat "$TMP/look")'"
[ "$(cat "$TMP/achievements")" = "|" ] || fail "PPSSPP was told of achievements: '$(cat "$TMP/achievements")'"
# Floppy's hardcore mode, and the achievements slot left, for this game only.
echo ra_hardcore=1 > "$CARD/Config/slot.state"
echo "a game's" > "$TMP/run/slot-achievements"
SLOT_RUN="$TMP/run" play
[ "$(cat "$TMP/achievements")" = "1|a game's" ] || fail "PPSSPP was told of '$(cat "$TMP/achievements")'"
[ ! -e "$TMP/run/slot-achievements" ] || fail "the next game could take this one's achievements"
rm -f "$CARD/Config/slot.state"
# Resume needs its marker and Floppy's "resume on insert" setting. With resume off, Floppy's own
# states go (an old one must never be resumed later); the player's numbered states always stay.
STATES="$CARD/Saves/PSP/PPSSPP_STATE"
resume_state() { # MARKER SETTING EXPECTED
	rm -f "$CARD/Config/psp-resume-state" "$CARD/Config/slot.state"
	[ -z "$1" ] || touch "$CARD/Config/psp-resume-state"
	[ -z "$2" ] || printf 'version=1\nresume_insert=%s\nresume_power_on=1\n' "$2" > "$CARD/Config/slot.state"
	echo own > "$STATES/ULES01367_1.00.floppy-resume.ppst"
	echo mine > "$STATES/ULES01367_1.00_0.ppst"
	play
	grep -qx "$3" "$TMP/resume-state" || fail "resume was $(cat "$TMP/resume-state") with marker '$1' and resume_insert '$2'"
	[ "$(cat "$STATES/ULES01367_1.00_0.ppst")" = mine ] || fail "a state of the player's was touched"
	if [ "$3" = 1 ]; then
		[ -f "$STATES/ULES01367_1.00.floppy-resume.ppst" ] || fail "Floppy's own state went while resume is on"
	else
		[ ! -e "$STATES/ULES01367_1.00.floppy-resume.ppst" ] \
			|| fail "Floppy's own state stayed with marker '$1' and resume_insert '$2'"
	fi
}
resume_state "" 1 0
resume_state marker 1 1
resume_state marker 0 0
resume_state marker "" 0
# In hardcore the state is not loaded, and stays while the game saves nothing, as on the other
# consoles. Once the game has saved it is set aside, whole, and can no longer come back over that save.
MINE="$STATES/ULES01367_1.00.floppy-resume.ppst"
OTHER="$STATES/ULUS10041_1.00.floppy-resume.ppst"
ASIDE="$CARD/Backups/saves"
hardcore() { # RA_HARDCORE RESUME_INSERT
	touch "$CARD/Config/psp-resume-state"
	printf 'resume_insert=%s\nra_hardcore=%s\n' "$2" "$1" > "$CARD/Config/slot.state"
}
ejected() { # CONTENT: a state left by Eject, after the last save and before the next one
	rm -rf "$ASIDE"
	echo "$1" > "$MINE"
	echo "another game's" > "$OTHER"
	touch -d '2020-01-02 00:00:00' "$MINE" "$OTHER"
	find "$CARD/Saves/PSP/SAVEDATA" -type f -exec touch -d '2020-01-01 00:00:00' {} +
}
kept() { find "$ASIDE" -type f 2> /dev/null; }
for insert in 1 0; do
	hardcore 1 "$insert"
	ejected "where Eject left it"
	: > "$TMP/idle"
	play
	rm -f "$TMP/idle"
	[ "$(cat "$MINE" 2> /dev/null)" = "where Eject left it" ] \
		|| fail "hardcore erased the state to resume from (resume_insert $insert)"
	[ -z "$(kept)" ] || fail "a state no save went past was set aside: $(kept)"
	play
	grep -qx 0 "$TMP/resume-state" || fail "PPSSPP was let at the state to resume from in hardcore"
	[ ! -e "$MINE" ] || fail "a state older than the save can still be resumed"
	case "$(kept)" in
	"$ASIDE"/[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/Saves/PSP/PPSSPP_STATE/ULES01367_1.00.floppy-resume.ppst) ;;
	*) fail "the state was not set aside alone, in the day's folder: '$(kept)'" ;;
	esac
	[ "$(cat "$(kept)")" = "where Eject left it" ] || fail "the state set aside is not the one Eject left"
	[ "$(cat "$OTHER")" = "another game's" ] || fail "another game lost its state to resume from"
done
# Others the same day take nobody's place.
for more in second third; do
	echo "$more" > "$MINE"
	touch -d '2020-01-02 00:00:00' "$MINE"
	play
done
[ "$(find "$ASIDE" -type f -exec cat {} + | sort | tr '\n' '|')" = "second|third|where Eject left it|" ] \
	|| fail "a state set aside took the place of another: $(kept)"
# A card that refuses: the state stays, in hardcore and after it, and PPSSPP is kept from it while
# it is older than the save. It is set aside once the card takes it.
ejected "where Eject left it"
echo file > "$ASIDE"
for on in 1 0; do
	hardcore "$on" 1
	play
	[ "$(cat "$MINE" 2> /dev/null)" = "where Eject left it" ] \
		|| fail "a state that could not be set aside was erased (hardcore $on)"
	grep -qx 0 "$TMP/resume-state" || fail "PPSSPP was let at a state older than the save (hardcore $on)"
	grep -q "could not be set aside" "$TMP/out.log" || fail "the log does not say a state could not be set aside"
done
rm -f "$ASIDE"
play
[ ! -e "$MINE" ] && [ "$(cat "$(kept)")" = "where Eject left it" ] \
	|| fail "the state was not set aside once the card took it"
grep -qx 1 "$TMP/resume-state" || fail "resume did not come back once the state was set aside"
# Out of hardcore, one newer than the saves is still PPSSPP's to resume.
ejected "where Eject left it"
play
[ "$(cat "$MINE")" = "where Eject left it" ] && [ -z "$(kept)" ] \
	|| fail "a state to resume from was set aside out of hardcore"

# slot's shortcuts, added once to what PPSSPP maps (its controls.ini has CRLF lines and a BOM).
setup
mkdir -p "$CARD/Saves/PSP/SYSTEM"
printf '\357\273\277[ControlMapping]\r\nUp = 1-19\r\nFast-forward = 1-61\r\n' > "$CARD/Saves/PSP/SYSTEM/controls.ini"
play
keys="$CARD/Saves/PSP/SYSTEM/controls.ini"
grep -qx "Save State = 10-196:10-192" "$keys" || fail "SELECT+R1 does not save a state: $(cat "$keys")"
grep -qx "Load State = 10-196:10-193" "$keys" || fail "SELECT+L1 does not load a state"
grep -qx "Fast-forward = 1-61,10-4010" "$keys" || fail "R2 does not fast-forward: $(cat "$keys")"
grep -q "^Up = 1-19" "$keys" || fail "the player's mapping was lost"
sed -i '/^Save State/d' "$keys"
play
grep -q "^Save State" "$keys" && fail "a shortcut the player took out came back"
# They follow the shortcuts picked in Floppy, on a card mapped long ago too, and at every change.
setup
mkdir -p "$CARD/Config" "$CARD/Saves/PSP/SYSTEM"
keys="$CARD/Saves/PSP/SYSTEM/controls.ini"
mark="$CARD/Saves/PSP/SYSTEM/slot-shortcuts"
picked() { printf 'save_state=%s\r\nload_state=%s\nfast_forward=%s\n' "$1" "$2" "$3" > "$CARD/Config/shortcuts.txt"; }
has() { grep -qx "$1" "$keys" || fail "$2: expected '$1' in $(cat "$keys")"; }
echo "slot's shortcuts, mapped once: SELECT+R1, SELECT+L1, R2" > "$mark"
printf '\357\273\277[ControlMapping]\nLoad State = 10-196:10-193\nSave State = 10-196:10-192\nUp = 1-19\nFast-forward = 1-61,10-4010\n' > "$keys"
picked select+l1 select+r1 r2
play
has "Save State = 10-196:10-193" "a card mapped long ago still saves on SELECT+R1"
has "Load State = 10-196:10-192" "a card mapped long ago still loads on SELECT+L1"
has "Fast-forward = 1-61,10-4010" "an unchanged shortcut moved"
has "Up = 1-19" "a game button was lost"
[ "$(grep -c . "$keys")" = 5 ] || fail "controls.ini gained or lost lines: $(cat "$keys")"
cp "$keys" "$TMP/keys.before"
play
cmp -s "$TMP/keys.before" "$keys" || fail "a second launch changed controls.ini"
# A key the player changed or took out in PPSSPP stays; a key added next to Floppy's stays too.
sed -i -e 's/^Save State = .*/Save State = 10-107/' -e '/^Load State/d' -e 's/^Fast-forward = .*/Fast-forward = 1-61,10-4010,10-106/' "$keys"
picked select+r1 "L1 + Select" start+l2
play
has "Save State = 10-107" "the player's own key was replaced"
grep -q "^Load State" "$keys" && fail "a shortcut the player took out came back after a change in Floppy"
has "Fast-forward = 1-61,10-197:10-4008,10-106" "R2 did not become START+L2"
# None, and what PPSSPP cannot hold (MENU opens its menu): Floppy's key goes, the player's stays.
picked none menu+x none
play
has "Fast-forward = 1-61,10-106" "a shortcut turned off in Floppy still works"
picked none none r2
play
has "Fast-forward = 1-61,10-106,10-4010" "a shortcut turned on again in Floppy did not come back"
# A new card takes them at once; an unknown button keeps the default, as in Floppy.
setup
mkdir -p "$CARD/Config"
picked l1+select nonsense none
play
has "Save State = 10-196:10-193" "a new card does not follow Floppy's shortcuts"
has "Load State = 10-196:10-193" "an unreadable shortcut lost its default"
grep -q "^Fast-forward" "$keys" && fail "a shortcut that is off was mapped"
# The undo buttons PPSSPP's French left in English.
setup
mkdir -p "$CARD/System/PPSSPP/assets/lang"
printf '[Pause]\r\nUndo last load = Undo last load\r\nUndo last save = Undo last save\r\nSave State = Sauvegarder\r\n' \
	> "$CARD/System/PPSSPP/assets/lang/fr_FR.ini"
play
lang="$CARD/System/PPSSPP/assets/lang/fr_FR.ini"
grep -qx "Undo last load = Annuler chargement" "$lang" || fail "Undo last load stayed English: $(cat "$lang")"
grep -qx "Undo last save = Annuler sauvegarde" "$lang" || fail "Undo last save stayed English"
grep -q "^Save State = Sauvegarder" "$lang" || fail "the rest of PPSSPP's French was touched"
# The same in the assets of Floppy's PPSSPP build.
setup
mkdir -p "$CARD/System/PPSSPP/assets-1.20.4/lang"
printf '[Pause]\r\nUndo last load = Undo last load\r\nUndo last save = Undo last save\r\nSave State = Sauvegarder\r\n' \
	> "$CARD/System/PPSSPP/assets-1.20.4/lang/fr_FR.ini"
play
lang="$CARD/System/PPSSPP/assets-1.20.4/lang/fr_FR.ini"
grep -qx "Undo last load = Annuler chargement" "$lang" || fail "Undo last load stayed English in assets-1.20.4: $(cat "$lang")"
grep -q "^Save State = Sauvegarder" "$lang" || fail "the rest of PPSSPP's French in assets-1.20.4 was touched"

# PPSSPP speaks Floppy's language at every launch, and nothing else of its settings moves: not a
# value with odd characters, not a key of the same name in another section, not the line ends.
setup
mkdir -p "$CARD/Config" "$CARD/Saves/PSP/SYSTEM"
ini="$CARD/Saves/PSP/SYSTEM/ppsspp.ini"
state="$CARD/Config/slot.state"
speaks() { # EXPECTED, with the slot.state in place
	[ "$(sed -n '/\[General\]/,/^\[S/s/^Language = //p' "$ini" | tr -d '\r')" = "$1" ] \
		|| fail "PPSSPP does not speak $1 with '$(cat "$state" 2>/dev/null)': $(cat "$ini")"
}
language() { # EXPECTED: the script alone, as psp.sh calls it
	AGS_SYNC=true sh "$CARD/System/external/psp-language.sh" "$state" "$ini" > "$TMP/out.log" 2>&1 \
		|| fail "psp-language.sh failed: $(cat "$TMP/out.log")"
	speaks "$1"
}
# Both sides through awk: Git for Windows' drops the \r it reads, every other keeps them.
untouched() {
	awk '{ print }' "$TMP/others.ini" > "$TMP/expected.ini"
	awk '!/^Language = (fr_FR|en_US)/' "$ini" | cmp -s - "$TMP/expected.ini" \
		|| fail "more than the language changed: $(cat "$ini")"
	[ -z "$(find "$CARD/Saves/PSP/SYSTEM" -name 'ppsspp.ini.*')" ] || fail "a temporary file was left behind"
}
printf '\357\273\277[General]\r\nPauseMenuExitsEmulator = True\r\nFirstRun = False\r\nCurrentDirectory = /a\\b & \303\251\r\n' > "$TMP/head.ini"
printf '[SystemParam]\r\nLanguage = theirs\r\nGameLanguage = -1\r\n' > "$TMP/tail.ini"
cat "$TMP/head.ini" "$TMP/tail.ini" > "$TMP/others.ini"
{ cat "$TMP/head.ini"; printf 'Language = fr_FR\r\n'; cat "$TMP/tail.ini"; } > "$ini"
printf 'volume=5\nlanguage=en\nlanguage_picked=1\n' > "$state"
play
speaks en_US
cmp -s "$ini" "$TMP/read.ini" || fail "PPSSPP started before its language was set"
untouched
printf 'language=fr\n' > "$state"
play
speaks fr_FR
untouched
# A language Floppy would have and PPSSPP is not told of: English. None saved: Floppy's default.
printf 'language=xx\n' > "$state"
language en_US
printf 'volume=5\n' > "$state"
language fr_FR
printf 'language=en\n' > "$state"
language en_US
rm -f "$state"
language fr_FR
untouched
# The games' own language, a number of the PSP's, and back to Floppy's.
games() { # EXPECTED LANGUAGE_OF_THE_GAMES
	printf 'language=fr\ngame_language=%s\n' "$2" > "$state"
	language fr_FR
	[ "$(sed -n '/\[SystemParam\]/,$s/^GameLanguage = //p' "$ini" | tr -d '\r')" = "$1" ] \
		|| fail "the games do not get $1 for $2: $(cat "$ini")"
	grep -q '^Language = theirs' "$ini" || fail "another section's Language was lost: $(cat "$ini")"
}
games 1 en
games 2 fr
games 3 es
games 4 de
games 5 it
games -1 floppy
# Settings that name no language, that are empty, or that are not there at all.
cp "$TMP/others.ini" "$ini"
printf 'language=en\n' > "$state"
language en_US
untouched
: > "$ini"
language en_US
rm -f "$ini"
language en_US
# A section name in a value or comment is just text.
printf '\357\273\277[Other]\r\n; [General]\r\nLanguage = mine\r\n[General] extra\r\nx = [General]\r\n[General]\r\nLanguage = fr_FR\r\n' > "$ini"
sed 's/fr_FR/en_US/' "$ini" > "$TMP/want.ini"
AGS_SYNC=true sh "$CARD/System/external/psp-language.sh" "$state" "$ini" || fail "language update failed"
cmp -s "$ini" "$TMP/want.ini" || fail "a mention of General counted as a section"
# A writable directory does not give permission to replace a read-only file.
printf '[General]\nLanguage = fr_FR\n' > "$ini"
chmod 444 "$ini"
AGS_SYNC=true sh "$CARD/System/external/psp-language.sh" "$state" "$ini" > "$TMP/out.log" 2>&1 \
	&& fail "read-only settings replaced"
grep -q 'read-only' "$TMP/out.log" && grep -qx 'Language = fr_FR' "$ini" || fail "read-only settings lost or no warning"
chmod 644 "$ini"
# A copy cut short (a full card) never replaces the player's settings.
printf '[General]\nLanguage = fr_FR\nmine\n' > "$ini"
mkdir "$TMP/bin"
printf '#!/bin/sh\nprintf "[General]\\nLanguage = en_US\\n"\n' > "$TMP/bin/awk"
chmod +x "$TMP/bin/awk"
PATH="$TMP/bin:$PATH" AGS_SYNC=true sh "$CARD/System/external/psp-language.sh" "$state" "$ini" > /dev/null \
	&& fail "a copy cut short was taken for a good one"
[ "$(cat "$ini")" = "$(printf '[General]\nLanguage = fr_FR\nmine')" ] \
	|| fail "a copy cut short replaced the player's settings: $(cat "$ini")"
[ ! -e "$ini.floppy-language" ] || fail "the copy cut short was left behind"
# The first launch of a card shipped in French, with Floppy in English.
setup
mkdir -p "$CARD/Config"
printf '[General]\nLanguage = fr_FR\nshipped\n' > "$CARD/System/PPSSPP/PSP/SYSTEM/ppsspp.ini"
printf 'language=en\n' > "$state"
play
speaks en_US
grep -qx shipped "$TMP/read.ini" || fail "the shipped settings were lost with the language"
# Shipped settings whose copy is cut short (a full card) are copied whole at the next launch: the
# language must not make a file of its own in their place.
rm -rf "$CARD/Saves"
rm -f "$TMP/bin/awk"
printf '#!/bin/sh\nfor to; do :; done\n: > "$to"\nexit 1\n' > "$TMP/bin/cp"
chmod +x "$TMP/bin/cp"
mkdir -p "$XDGH/ppsspp" "$CARD/Saves/PSP/SYSTEM"
(PATH="$TMP/bin:$PATH"; play)
[ ! -e "$ini" ] || fail "settings cut short, or the language alone, took the shipped ones' place: $(cat "$ini")"
play
speaks en_US
grep -qx shipped "$ini" || fail "the shipped settings were not copied at the next launch"

# slot's console filter carries over to PPSSPP when it is LCD 1x or LCD PSP.
setup
mkdir -p "$CARD/Config" "$CARD/Saves/PSP/SYSTEM"
ini="$CARD/Saves/PSP/SYSTEM/ppsspp.ini"
printf '\357\273\277[General]\r\nx = 1\r\n' > "$ini"
echo "shader_ps1=lcd1x_psp" > "$CARD/Config/slot.state"
play
[ -f "$CARD/Saves/PSP/shaders/slot.ini" ] && [ -f "$CARD/Saves/PSP/shaders/slot-lcd1x-psp.fsh" ] \
	|| fail "the filters were not put in the memory stick's shaders"
grep -qx "PostShader1 = SlotLcdPsp" "$ini" || fail "LCD PSP did not carry over: $(cat "$ini")"
echo "shader_ps1=lcd1x" > "$CARD/Config/slot.state"
play
grep -qx "PostShader1 = SlotLcd1x" "$ini" || fail "LCD 1x did not carry over"
[ "$(grep -c "^PostShader1" "$ini")" = 1 ] || fail "PostShader1 written twice: $(cat "$ini")"
echo "shader_ps1=crt" > "$CARD/Config/slot.state"
play
grep -qx "PostShader1 = Off" "$ini" || fail "slot's filter went off LCD and PPSSPP kept it"
sed -i 's/^PostShader1 = .*/PostShader1 = FXAA/' "$ini"
play
grep -qx "PostShader1 = FXAA" "$ini" || fail "a filter chosen in PPSSPP was taken away"

# Settings seeded from the release, which may have no [ControlMapping] yet.
setup
play
grep -qx "Save State = 10-196:10-192" "$CARD/Saves/PSP/SYSTEM/controls.ini" \
	|| fail "no shortcuts without a [ControlMapping] section: $(cat "$CARD/Saves/PSP/SYSTEM/controls.ini")"

# A power cut can leave a settings file empty on the card: the shipped one takes its place again,
# with slot's shortcuts even though the marker says they were mapped once.
setup
play
SYSTEM="$CARD/Saves/PSP/SYSTEM"
[ -f "$SYSTEM/slot-shortcuts" ] || fail "the shortcuts were mapped and no marker says so"
: > "$SYSTEM/ppsspp.ini"
: > "$SYSTEM/controls.ini"
play
grep -qx shipped "$TMP/read.ini" || fail "an empty ppsspp.ini kept the shipped settings out"
grep -qx shipped "$SYSTEM/controls.ini" || fail "an empty controls.ini kept the shipped one out"
for key in "Save State = 10-196:10-192" "Load State = 10-196:10-193" "Fast-forward = 10-4010"; do
	grep -qx "$key" "$SYSTEM/controls.ini" || fail "controls.ini came back without '$key': $(cat "$SYSTEM/controls.ini")"
done
# On a full card they cannot come back yet: nothing else may be written in the empty files (the
# language, the filter, the shortcuts), or the shipped ones would stay out for good.
mkdir -p "$CARD/Config" "$TMP/bin"
echo "shader_ps1=lcd1x" > "$CARD/Config/slot.state"
printf '#!/bin/sh\nfor to; do :; done\n: > "$to"\nexit 1\n' > "$TMP/bin/cp"
chmod +x "$TMP/bin/cp"
for f in ppsspp.ini controls.ini; do : > "$SYSTEM/$f"; done
rm -f "$SYSTEM/slot-shortcuts"
# As after a restart: /run is empty. The game must still find its saves, and keep them on the card.
rm -rf "$XDGH"
SAVES="$CARD/Saves/PSP/SAVEDATA"
rm -rf "$SAVES/ULES01367"
(PATH="$TMP/bin:$PATH"; play)
[ -L "$XDGH/ppsspp/PSP" ] || fail "settings that could not be copied left the game without the card's saves"
[ -f "$SAVES/ULES01367/DATA.BIN" ] || fail "the save did not reach the card when the settings could not be copied"
for f in ppsspp.ini controls.ini; do
	[ ! -s "$SYSTEM/$f" ] || fail "$f was written before the shipped one was back: $(cat "$SYSTEM/$f")"
done
rm -f "$TMP/bin/cp"
mkdir "$SYSTEM/controls.ini.new" # even with a folder in the way of the copy
play
grep -qx shipped "$TMP/read.ini" || fail "the shipped ppsspp.ini did not come back once the card had room"
grep -qx "Save State = 10-196:10-192" "$SYSTEM/controls.ini" || fail "the shortcuts did not come back once the card had room"

# An earlier PPSSPP left a real memory stick on the console.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/OLD" "$VENDOR/PSP/SAVEDATA/BOTH" "$CARD/Saves/PSP/SAVEDATA/BOTH"
echo console > "$VENDOR/PSP/SAVEDATA/OLD/DATA.BIN"
echo console > "$VENDOR/PSP/SAVEDATA/BOTH/DATA.BIN"
echo card > "$CARD/Saves/PSP/SAVEDATA/BOTH/DATA.BIN"
play
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/OLD/DATA.BIN" 2>/dev/null)" = console ] \
	|| fail "a save left on the console was not brought to the card"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/BOTH/DATA.BIN")" = card ] \
	|| fail "a save on the card was overwritten by the console's"
[ -d "$VENDOR/PSP" ] && [ ! -L "$VENDOR/PSP" ] || fail "the console's memory stick was moved or replaced"
[ "$(cat "$VENDOR/PSP/SAVEDATA/BOTH/DATA.BIN")" = console ] || fail "a save the card already had was taken off the console"
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "the console's saves are all on the card and no marker says so"
[ -L "$XDGH/ppsspp/PSP" ] || fail "the memory stick was not pointed at the card after the move"

# A read-only console keeps what was copied from it: a save the player then deletes on the card
# must not come back from the console at the next launch.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/GONE"
echo console > "$VENDOR/PSP/SAVEDATA/GONE/DATA.BIN"
play
[ -f "$CARD/Saves/PSP/SAVEDATA/GONE/DATA.BIN" ] || fail "a save left on the console was not brought to the card"
echo console > "$VENDOR/PSP/SAVEDATA/GONE/DATA.BIN"
rm -rf "$CARD/Saves/PSP/SAVEDATA/GONE"
play
[ -e "$CARD/Saves/PSP/SAVEDATA/GONE" ] && fail "a save the player deleted came back from the console"

# A console save that could not reach the card (here a file stands where its folder goes) is
# tried again at the next launch.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/BLOCKED" "$CARD/Saves/PSP/SAVEDATA"
echo console > "$VENDOR/PSP/SAVEDATA/BLOCKED/DATA.BIN"
echo obstacle > "$CARD/Saves/PSP/SAVEDATA/BLOCKED"
play
[ -e "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] && fail "a save that could not be moved was marked as merged"
grep -q "some saves stayed in $VENDOR/PSP" "$TMP/out.log" || fail "the log does not say a save stayed on the console"
rm -f "$CARD/Saves/PSP/SAVEDATA/BLOCKED"
play
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/BLOCKED/DATA.BIN" 2>/dev/null)" = console ] \
	|| fail "a save that could not be moved was not tried again"
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "no marker once every console save is on the card"

# The console's storage fails to be read once and does not name every save: those left out are not
# taken for merged, and come over at the next launch.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/SEEN" "$VENDOR/PSP/SAVEDATA/UNSEEN" "$TMP/bin"
echo seen > "$VENDOR/PSP/SAVEDATA/SEEN/DATA.BIN"
echo unseen > "$VENDOR/PSP/SAVEDATA/UNSEEN/DATA.BIN"
printf '#!/bin/sh\n%s "$@" | grep -v UNSEEN\nexit 1\n' "$(command -v find)" > "$TMP/bin/find"
chmod +x "$TMP/bin/find"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/find"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/SEEN/DATA.BIN" 2>/dev/null)" = seen ] || fail "a save that could be read did not reach the card"
[ ! -e "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "a console that could not be read whole was marked as merged"
grep -q "some saves stayed in $VENDOR/PSP" "$TMP/out.log" || fail "the log does not say the console could not be read whole"
play
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/UNSEEN/DATA.BIN" 2>/dev/null)" = unseen ] || fail "a save missed by a failed read was not tried again"
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "no marker once the console was read whole"

# A folder on the card has the name of a console save: it is left alone, and the save waits.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/FOLDER" "$CARD/Saves/PSP/SAVEDATA/FOLDER/DATA.BIN"
echo console > "$VENDOR/PSP/SAVEDATA/FOLDER/DATA.BIN"
echo card > "$CARD/Saves/PSP/SAVEDATA/FOLDER/DATA.BIN/KEEP"
play
[ "$(ls "$CARD/Saves/PSP/SAVEDATA/FOLDER/DATA.BIN")" = KEEP ] || fail "a console save was written in a folder of the card"
[ "$(cat "$VENDOR/PSP/SAVEDATA/FOLDER/DATA.BIN" 2>/dev/null)" = console ] || fail "a save a folder kept off the card was taken off the console"
[ ! -e "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "a save a folder kept off the card was marked as merged"
rm -rf "$CARD/Saves/PSP/SAVEDATA/FOLDER/DATA.BIN"
play
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/FOLDER/DATA.BIN" 2>/dev/null)" = console ] || fail "a save a folder kept off the card was not tried again"
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "no marker once the folder was gone and the save on the card"

# A name on two lines is no save's, and is not read as two files. It stays where it is, and the
# saves beside it come over.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/GOOD" "$VENDOR/PSP/SAVEDATA/TWO
AWAY" "$TMP/away"
echo good > "$VENDOR/PSP/SAVEDATA/GOOD/DATA.BIN"
echo two > "$VENDOR/PSP/SAVEDATA/TWO
AWAY/FILE"
echo away > "$TMP/away/FILE"
ln -s "$TMP/away" "$VENDOR/PSP/AWAY"
play
[ "$(cat "$TMP/away/FILE" 2>/dev/null)" = away ] || fail "a file that is not a save was taken off the console"
[ ! -e "$CARD/Saves/PSP/AWAY" ] || fail "a file that is not a save reached the card"
[ "$(cat "$VENDOR/PSP/SAVEDATA/TWO
AWAY/FILE" 2>/dev/null)" = two ] || fail "a file with a name on two lines was touched"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/GOOD/DATA.BIN" 2>/dev/null)" = good ] || fail "a name on two lines kept a save off the card"
# It would never come over: waiting for it would bring back, each time, what the player deletes.
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "a name on two lines keeps the console's saves coming back"
grep -q "a name on two lines stays in $VENDOR/PSP" "$TMP/out.log" || fail "the log does not say a name on two lines was left"
grep -q "tried again" "$TMP/out.log" && fail "the log says a name on two lines is tried again"

# A card that fills up while a console save is copied to it: the piece written is not taken for the
# save, which comes over whole once the card has room. mv is cut short too, as it copies from one
# storage to another.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/WHOLE" "$TMP/bin"
SAVE="$CARD/Saves/PSP/SAVEDATA/WHOLE/DATA.BIN"
echo "a whole save" > "$VENDOR/PSP/SAVEDATA/WHOLE/DATA.BIN"
printf '#!/bin/sh\nfor to; do :; done\nprintf "a who" > "$to"\nexit 1\n' > "$TMP/bin/cp"
cp "$TMP/bin/cp" "$TMP/bin/mv"
chmod +x "$TMP/bin/cp" "$TMP/bin/mv"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/cp" "$TMP/bin/mv"
[ ! -e "$SAVE" ] || fail "a console save cut short was left on the card: $(cat "$SAVE")"
[ "$(ls "$CARD/Saves/PSP/SAVEDATA/WHOLE" "$CARD/Saves/PSP/SYSTEM" | grep -c '\.new$')" = 0 ] \
	|| fail "the piece of a console save was left behind on the card"
[ ! -e "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "a console save cut short was marked as merged"
[ "$(cat "$VENDOR/PSP/SAVEDATA/WHOLE/DATA.BIN")" = "a whole save" ] || fail "a console save cut short was taken off the console"
play
[ "$(cat "$SAVE" 2>/dev/null)" = "a whole save" ] || fail "a console save cut short did not come over whole at the next launch"
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "no marker once the console save is whole on the card"

# A read-only console: the save is copied, and stays there too.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/KEPT" "$TMP/bin"
echo kept > "$VENDOR/PSP/SAVEDATA/KEPT/DATA.BIN"
printf '#!/bin/sh\ncase "$*" in *"%s"*) exit 1 ;; esac\nexec %s "$@"\n' "$VENDOR" "$(command -v rm)" > "$TMP/bin/rm"
chmod +x "$TMP/bin/rm"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/rm"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/KEPT/DATA.BIN" 2>/dev/null)" = kept ] || fail "a read-only console's save did not reach the card"
[ -f "$VENDOR/PSP/SAVEDATA/KEPT/DATA.BIN" ] || fail "the console was not read-only: this test proves nothing"
[ -f "$CARD/Saves/PSP/SYSTEM/vendor-merged" ] || fail "a read-only console's saves would be copied again and again"
rm -rf "$CARD/Saves/PSP/SAVEDATA/KEPT"
play
[ ! -e "$CARD/Saves/PSP/SAVEDATA/KEPT" ] || fail "a save the player deleted came back from a read-only console"

# While a console save is copied, no other save is written over or taken away, whatever its name.
# First: both D.BIN and D.BIN.new are on the console, and D.BIN.new comes over first.
setup
NAMES="$CARD/Saves/PSP/SAVEDATA/NAMES"
mkdir -p "$VENDOR/PSP/SAVEDATA/NAMES" "$TMP/bin"
echo one > "$VENDOR/PSP/SAVEDATA/NAMES/D.BIN"
echo two > "$VENDOR/PSP/SAVEDATA/NAMES/D.BIN.new"
printf '#!/bin/sh\n%s "$@" | sort -r\n' "$(command -v find)" > "$TMP/bin/find"
chmod +x "$TMP/bin/find"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/find"
[ "$(cat "$NAMES/D.BIN" 2>/dev/null)" = one ] || fail "D.BIN did not reach the card next to D.BIN.new"
[ "$(cat "$NAMES/D.BIN.new" 2>/dev/null)" = two ] || fail "D.BIN.new was lost while D.BIN was copied"

# A D.BIN.new the card already has.
setup
NAMES="$CARD/Saves/PSP/SAVEDATA/NAMES"
mkdir -p "$VENDOR/PSP/SAVEDATA/NAMES" "$NAMES"
echo one > "$VENDOR/PSP/SAVEDATA/NAMES/D.BIN"
echo card > "$NAMES/D.BIN.new"
play
[ "$(cat "$NAMES/D.BIN" 2>/dev/null)" = one ] || fail "D.BIN did not reach a card that has a D.BIN.new"
[ "$(cat "$NAMES/D.BIN.new" 2>/dev/null)" = card ] || fail "the card's D.BIN.new was lost while D.BIN was copied"

# The same on a full card.
setup
NAMES="$CARD/Saves/PSP/SAVEDATA/NAMES"
mkdir -p "$VENDOR/PSP/SAVEDATA/NAMES" "$NAMES" "$TMP/bin"
echo one > "$VENDOR/PSP/SAVEDATA/NAMES/D.BIN"
echo card > "$NAMES/D.BIN.new"
printf '#!/bin/sh\nexit 1\n' > "$TMP/bin/cp"
chmod +x "$TMP/bin/cp"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/cp"
[ "$(cat "$NAMES/D.BIN.new" 2>/dev/null)" = card ] || fail "a full card lost its D.BIN.new"

# A folder D.BIN.new on the card, and one where the save is put together.
setup
NAMES="$CARD/Saves/PSP/SAVEDATA/NAMES"
mkdir -p "$VENDOR/PSP/SAVEDATA/NAMES" "$NAMES/D.BIN.new" "$CARD/Saves/PSP/SYSTEM/bring.new"
echo one > "$VENDOR/PSP/SAVEDATA/NAMES/D.BIN"
echo card > "$NAMES/D.BIN.new/KEEP"
play
[ -f "$NAMES/D.BIN" ] && [ "$(cat "$NAMES/D.BIN")" = one ] || fail "D.BIN did not come over as a file: $(ls -R "$NAMES")"
[ "$(cat "$NAMES/D.BIN.new/KEEP" 2>/dev/null)" = card ] || fail "the card's folder D.BIN.new was changed"

# The longest name a card takes, 255 characters: there is no room to add to it.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/LONG"
long="$(printf '%0255d' 0)"
echo long > "$VENDOR/PSP/SAVEDATA/LONG/$long"
play
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/LONG/$long" 2>/dev/null)" = long ] || fail "a save with a 255-character name did not reach the card"

# A power cut during the copy (here the copying shell is killed), then the save reaches the card
# another way (a sync, slot's own PSP core): the piece goes all the same.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/CUT" "$TMP/bin"
SAVE="$CARD/Saves/PSP/SAVEDATA/CUT/DATA.BIN"
echo "a whole save" > "$VENDOR/PSP/SAVEDATA/CUT/DATA.BIN"
printf '#!/bin/sh\ncase "$1" in "%s"*) printf "a who" > "$2"; kill -9 $PPID; exit 1 ;; esac\nexec %s "$@"\n' \
	"$VENDOR" "$(command -v cp)" > "$TMP/bin/cp"
chmod +x "$TMP/bin/cp"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/cp"
[ "$(find "$CARD/Saves/PSP" -name '*.new' | wc -l)" -eq 1 ] || fail "the copy was not cut: this test proves nothing"
[ ! -e "$SAVE" ] || fail "a console save cut by a power cut took its name"
echo synced > "$SAVE"
play
[ "$(cat "$SAVE")" = synced ] || fail "a save on the card was overwritten by the console's"
[ "$(find "$CARD/Saves/PSP" -name '*.new' | wc -l)" -eq 0 ] || fail "the piece of a cut copy stayed on the card for good"

# The save is written for good before it takes its name, and has its name for good before the
# console's goes. Its date comes along: the sync between consoles keeps the newer one.
setup
mkdir -p "$VENDOR/PSP/SAVEDATA/DATED" "$TMP/bin"
SAVE="$CARD/Saves/PSP/SAVEDATA/DATED/DATA.BIN"
echo dated > "$VENDOR/PSP/SAVEDATA/DATED/DATA.BIN"
touch -t 202001020304 "$VENDOR/PSP/SAVEDATA/DATED/DATA.BIN" "$TMP/dated"
cat > "$TMP/bin/fake-sync" <<EOF
#!/bin/sh
on() { [ -s "\$1" ] && echo yes || echo no; }
echo "piece \$(on "$CARD/Saves/PSP/SYSTEM/bring.new") card \$(on "$SAVE") console \$(on "$VENDOR/PSP/SAVEDATA/DATED/DATA.BIN")" >> "$TMP/syncs"
EOF
chmod +x "$TMP/bin/fake-sync"
rm -f "$TMP/syncs"
SYNC="$TMP/bin/fake-sync"
play
SYNC=true
[ "$(head -n 2 "$TMP/syncs" 2>/dev/null)" = "piece yes card no console yes
piece no card yes console yes" ] || fail "a console save was not written for good at each step: $(cat "$TMP/syncs" 2>/dev/null)"
[ ! -e "$VENDOR/PSP/SAVEDATA/DATED/DATA.BIN" ] || fail "a save brought to the card stayed on the console"
[ ! "$SAVE" -nt "$TMP/dated" ] && [ ! "$SAVE" -ot "$TMP/dated" ] || fail "a console save lost its date: $(ls -l "$SAVE")"

# On the card itself a save only changes folders, which needs no room: a full card must not keep
# it in System/PPSSPP/PSP, which an update clears.
setup
mkdir -p "$CARD/System/PPSSPP/PSP/SAVEDATA/FULL" "$TMP/bin"
echo full > "$CARD/System/PPSSPP/PSP/SAVEDATA/FULL/DATA.BIN"
printf '#!/bin/sh\nfor to; do :; done\n: > "$to"\nexit 1\n' > "$TMP/bin/cp"
chmod +x "$TMP/bin/cp"
(PATH="$TMP/bin:$PATH"; play)
rm -f "$TMP/bin/cp"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/FULL/DATA.BIN" 2>/dev/null)" = full ] || fail "a full card kept a save in System/PPSSPP/PSP"

# Saves an earlier psp.sh let PPSSPP write in System/PPSSPP/PSP, which an update clears.
setup
mkdir -p "$CARD/System/PPSSPP/PSP/SAVEDATA/OLDGAME" "$CARD/System/PPSSPP/PSP/PPSSPP_STATE"
echo old > "$CARD/System/PPSSPP/PSP/SAVEDATA/OLDGAME/DATA.BIN"
echo state > "$CARD/System/PPSSPP/PSP/PPSSPP_STATE/OLDGAME_1.00.ppst"
play
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/OLDGAME/DATA.BIN" 2>/dev/null)" = old ] \
	|| fail "a save in System/PPSSPP/PSP was not moved to Saves/PSP"
[ -f "$CARD/Saves/PSP/PPSSPP_STATE/OLDGAME_1.00.ppst" ] || fail "a state in System/PPSSPP/PSP was not moved"
grep -qx shipped "$CARD/Saves/PSP/SYSTEM/ppsspp.ini" || fail "the shipped settings were not seeded"
[ "$(readlink "$XDGH/ppsspp/PSP")" = "$CARD/Saves/PSP" ] || fail "PPSSPP's data folder is not Saves/PSP"

# A link left pointing somewhere else is put right.
setup
mkdir -p "$XDGH/ppsspp"
ln -s "$TMP/elsewhere" "$XDGH/ppsspp/PSP"
play
[ "$(readlink "$XDGH/ppsspp/PSP")" = "$CARD/Saves/PSP" ] || fail "a stale link was kept"

# The console's own storage cannot be written (its root is read-only on a cold start): PPSSPP
# still gets Saves/PSP.
setup
echo file > "$TMP/vendor"
play
[ "$(readlink "$XDGH/ppsspp/PSP")" = "$CARD/Saves/PSP" ] \
	|| fail "no memory stick when the console's storage cannot be written: $(cat "$TMP/out.log")"
[ "$(cat "$CARD/Saves/PSP/SAVEDATA/ULES01367/DATA.BIN" 2>/dev/null)" = "/games/A Game.iso" ] \
	|| fail "the save did not land in Saves/PSP when the console's storage cannot be written"

# With SSH on, what brings WiFi back ended while the game ran and left its number to another program,
# which is not to be stopped. Only root on Linux can choose the next number.
setup
mkdir -p "$CARD/Config/ssh"
echo key > "$CARD/Config/ssh/authorized_keys"
: > "$CARD/Config/wifi.conf"
cat > "$CARD/System/slotlink.sh" <<EOF
echo "\$1 \$2" >> "$TMP/calls"
[ "\$2" != start ] || echo \$PPID > "$TMP/fell"
exit 1
EOF
cat >> "$CARD/System/PPSSPP/PPSSPPSDL" <<EOF
n=0
until [ -s "$TMP/fell" ] || [ "\$n" -ge 50 ]; do n=\$((n + 1)); sleep 0.1; done
fell=\$(cat "$TMP/fell"); next=/proc/sys/kernel/ns_last_pid
[ -w "\$next" ] || exit 0
for _ in 1 2 3 4 5 6 7 8 9 10; do
	sleep 0.1
	echo \$((fell - 1)) > "\$next"
	sleep 30 &
	[ "\$!" != "\$fell" ] || { echo "\$!" > "$TMP/heir"; exit 0; }
	kill "\$!"
done
EOF
LAB=
play
unset LAB
grep -qx "wifi stop" "$TMP/calls" || fail "the lab's WiFi was left on"
if [ -s "$TMP/heir" ]; then
	kill "$(cat "$TMP/heir")" 2> /dev/null || fail "another program was stopped for the lab"
else
	echo "psp: not checked here, it takes root on Linux: the number the lab left to another program"
fi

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
	setup
	mkdir -p "$CARD/Config/ssh"
	echo key > "$CARD/Config/ssh/authorized_keys"
	: > "$CARD/Config/wifi.conf"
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
game() { printf 'echo $$ > "%s"\n%s\n' "$TMP/game.pid" "$1" >> "$CARD/System/PPSSPP/PPSSPPSDL"; }
LAB=
radio
game 'sleep 1'
play
# The console's WiFi shows up once the game is over: nothing is left waiting for it.
mkdir "$TMP/radio/net/wlan0"
sleep 3
[ ! -e "$TMP/radio/asked" ] || fail "WiFi came up after a game that ended before wlan0 was there"
radio
mkdir "$TMP/radio/net/wlan0"
game "file=\"$TMP/radio/asked\"; $come"
play
file="$TMP/radio/joined"
eval "$come"
[ -e "$file" ] || fail "the lab never asked for WiFi"
[ ! -e "$TMP/radio/up" ] || fail "WiFi stayed up after a game that ended while it was joining"

# What brings WiFi up may never answer: the way back to slot does not wait for it.
radio
mkdir "$TMP/radio/net/wlan0"
supplicant 'exec sleep 40'
game "file=\"$TMP/radio/asked\"; $come"
begun=$(date +%s)
play
took=$(($(date +%s) - begun))
[ -e "$TMP/radio/asked" ] || fail "the lab never asked for WiFi that does not answer"
[ "$took" -lt 25 ] || fail "back after ${took}s: it waited for WiFi that does not answer"

# The game ends while an address is asked for, and nothing says yet who asks: it is stopped too.
radio
mkdir "$TMP/radio/net/wlan0"
supplicant ": > \"$TMP/radio/ctrl/wlan0\""
printf '#!/bin/sh\necho $$ > "%s"\nexec sleep 60\n' "$TMP/radio/dhcp.pid" > "$TMP/radio/dhcp"
chmod +x "$TMP/radio/dhcp"
AGS_UDHCPC="$TMP/radio/dhcp"
game "file=\"$TMP/radio/dhcp.pid\"; $come"
play
[ -s "$TMP/radio/dhcp.pid" ] || fail "no address was asked for"
! kill -0 "$(cat "$TMP/radio/dhcp.pid")" 2> /dev/null || fail "an address is still asked for after the game"
# The tool that empties the address may hang with the driver: the way back does not wait for it.
radio
mkdir "$TMP/radio/net/wlan0"
supplicant ": > \"$TMP/radio/ctrl/wlan0\""
printf '#!/bin/sh\ncase "$*" in *flush*) : > "%s"; exec sleep 30 ;; esac\n' "$TMP/radio/flushed" > "$TMP/radio/ip"
chmod +x "$TMP/radio/ip"
AGS_IP="$TMP/radio/ip"
game "file=\"$TMP/radio/asked\"; $come"
begun=$(date +%s)
play
took=$(($(date +%s) - begun))
[ -e "$TMP/radio/flushed" ] || fail "the address was not emptied after the game"
[ "$took" -lt 25 ] || fail "back after ${took}s: it waited for a driver that hangs"

# What brings WiFi up is slower than the script is patient, and would end by itself: it is stopped.
radio
mkdir "$TMP/radio/net/wlan0"
supplicant "echo \$\$ > \"$TMP/radio/slow.pid\"
$told
sleep 13
: > \"$TMP/radio/up\""
game "file=\"$TMP/radio/slow.pid\"; $come"
play
[ -s "$TMP/radio/slow.pid" ] || fail "the lab never asked for slow WiFi"
if kill -0 "$(cat "$TMP/radio/slow.pid")" 2> /dev/null; then
	file="$TMP/radio/up"
	eval "$come"
	[ ! -e "$file" ] || fail "WiFi came up after the game"
	fail "WiFi is still on its way after the game"
fi
[ ! -e "$TMP/radio/up" ] || fail "WiFi came up after the game"

# What asks for an address may be stuck in the kernel, where KILL does not reach it.
radio
mkdir "$TMP/radio/net/wlan0"
supplicant ": > \"$TMP/radio/ctrl/wlan0\""
printf '#!/bin/sh\necho $$ > "%s"\nexec touch "%s"\n' "$TMP/radio/dhcp.pid" "$TMP/disk/stuck" > "$TMP/radio/dhcp"
chmod +x "$TMP/radio/dhcp"
AGS_UDHCPC="$TMP/radio/dhcp"
if freeze; then
	game "file=\"$TMP/radio/dhcp.pid\"; $come; sleep 1"
	whole_sleep
	begun=$(date +%s)
	(PATH="$TMP/whole:$PATH"; play)
	took=$(($(date +%s) - begun))
	[ "$took" -lt 25 ] || fail "back after ${took}s: it waited for what is stuck in the kernel"
	kill -0 "$(cat "$TMP/radio/dhcp.pid")" 2> /dev/null || fail "nothing was stuck in the kernel"
else
	echo "psp: not checked here, it takes root on Linux: a driver stuck in the kernel"
fi
thaw
unset LAB AGS_NET_SYS AGS_RUN AGS_CTRL_DIR AGS_UDHCPC AGS_WPA_SUPPLICANT AGS_WPA_CLI AGS_IP AGS_RFKILL

echo "psp: all passed"
