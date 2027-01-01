#!/bin/sh
# Floppy: runs one PSP game in the standalone PPSSPP Floppy builds (PPSSPPSDL, PPSSPP v1.20.4,
# recipe in cores/ppsspp/), which draws with the GPU. Called by launch_frontend.sh with the
# game's path; slot starts again when PPSSPP quits.
#
# System/PPSSPP/ holds that PPSSPP, its assets (assets-1.20.4/, found from the working folder)
# and, in lib/, the runtime of Anbernic's own OS it runs on (the SDL with Anbernic's "mali"
# video driver, glibc...): PPSSPPSDL finds lib/ through its rpath. The GPU driver (libEGL,
# libGLESv2, libmali) is BaseOS's. lib/gl/ stays an option: a player who puts Anbernic's own
# Mali there gets it tried first (not tested with Floppy's build). If PPSSPP cannot start with
# either, it leaves System/PPSSPP/broken and slot plays PSP games on its own core again until
# it is deleted.
SYS="$(cd "$(dirname "$0")/.." && pwd)"
SD="$(dirname "$SYS")"
DIR="$SYS/PPSSPP"
ROM="$1"
cd "$DIR" || exit 1
chmod +x PPSSPPSDL lib/ld-linux-aarch64.so.1 2>/dev/null

export HOME="$DIR/home"
mkdir -p "$HOME"
# SDL tells pads from keyboards by the properties udevd keeps in /run/udev/data. BaseOS
# before 1.6.0 has libudev but runs no udevd, so SDL guesses, and its guess wants ABS_X/ABS_Y:
# the console's buttons (ANBERNIC-keys: buttons and a hat, plus KEY_ESC) pass for a keyboard, and
# PPSSPP gets no button at all (only KEY_ESC, which opens its menu). The entries udevd would write
# are written here: a device the kernel also gives a js* node is a joystick, any other a keyboard.
UDEV="${AGS_UDEV_DATA:-/run/udev/data}"
INPUT="${AGS_INPUT_SYS:-/sys/class/input}"
made=""
if [ ! -e /run/udev/control ] && mkdir -p "$UDEV" 2>/dev/null; then
	for ev in "$INPUT"/event*; do
		[ -r "$ev/dev" ] || continue
		db="$UDEV/c$(cat "$ev/dev")"
		[ -e "$db" ] && continue
		kind=KEYBOARD
		ls -d "$ev"/device/js* > /dev/null 2>&1 && kind=JOYSTICK
		{
			echo "E:ID_INPUT=1"
			echo "E:ID_INPUT_$kind=1"
			[ "$kind" = KEYBOARD ] && echo "E:ID_INPUT_KEY=1"
		} > "$db"
		made="$made $db"
		echo "input: $(cat "$ev/device/name" 2>/dev/null) is a $kind"
	done
fi
# The mapping PPSSPP ships for the console's buttons (assets-1.20.4/gamecontrollerdb.txt) leaves out
# MENU (button 8): with it as "guide", MENU opens PPSSPP's own menu, the way back to slot.
export SDL_GAMECONTROLLERCONFIG="${SDL_GAMECONTROLLERCONFIG:-19000000010000000100000000010000,ANBERNIC-keys,platform:Linux,a:b1,b:b0,x:b2,y:b3,back:b6,guide:b8,start:b7,leftstick:b9,rightstick:b12,leftshoulder:b4,rightshoulder:b5,dpup:h0.1,dpleft:h0.8,dpdown:h0.4,dpright:h0.2,leftx:a0,lefty:a1,rightx:a2,righty:a3,lefttrigger:b10,righttrigger:b11,}"

# Where Floppy's PPSSPP keeps things: everything (PSP/SYSTEM/ppsspp.ini, controls.ini,
# PSP/SAVEDATA, PPSSPP_STATE, CACHE) under $XDG_CONFIG_HOME/ppsspp/PSP, nothing on the console.
# That PSP/ folder is made a link to Saves/PSP on the card, where slot's PSP core keeps its own
# saves: a game's saves follow it whichever of the two plays it, and updates, which clear from
# System/ whatever they do not ship, never reach them. FAT has no links, so XDG_CONFIG_HOME is
# a folder under /run. The settings shipped in System/PPSSPP/PSP/SYSTEM are copied there once;
# after that they are the player's. Saves an earlier PPSSPP left in System/PPSSPP/PSP move
# there, never overwriting. Those Anbernic's own PPSSPP left on the console
# (/mnt/vendor/deep/ppsspp/PSP) move there once per card, never overwriting (copied, and left
# in place, when the console's storage is read-only). The marker is the card's: a card moved to
# another console does not pick up that console's Anbernic saves.
VENDOR="${AGS_PPSSPP_STICK:-/mnt/vendor/deep/ppsspp}"
XDGH="${AGS_PPSSPP_XDG:-/run/slot-ppsspp}"
SYNC="${AGS_SYNC:-sync}"
STICK="$SD/Saves/PSP"
export XDG_CONFIG_HOME="$XDGH"

PIECE="$STICK/SYSTEM/bring.new"
# bring FROM TO: a save comes to the card from the console's storage. It takes its name only once
# whole and written: a piece left by a full card or a power cut would pass for the save. Until then
# it is $PIECE: in SYSTEM/, where no save goes and the sync between consoles does not look. FROM goes
# last, and stays when that storage is read-only. Not for a save already on the card: mv only
# renames it there, which needs no room.
bring() {
	if cp "$1" "$PIECE" && { touch -r "$1" "$PIECE" 2> /dev/null || :; } && $SYNC \
		&& mv -f "$PIECE" "$2"; then
		$SYNC
		rm -f "$1"
	else
		rm -f "$PIECE"
	fi
}

NL='
'
# merge FROM: what FROM holds (but its SYSTEM/) joins Saves/PSP, never overwriting. A name on two
# lines would be read as two files: it is left where it is.
merge() {
	(cd "$1" && find . -type f ! -path "*$NL*") | while IFS= read -r f; do
		case "$f" in ./SYSTEM/*) continue ;; esac
		[ -e "$STICK/$f" ] && continue
		mkdir -p "$(dirname "$STICK/$f")" || continue
		case "$1" in
		"$SD"/*) mv "$1/$f" "$STICK/$f" ;;
		*) bring "$1/$f" "$STICK/$f" ;;
		esac
	done
}

# link AT: AT becomes a link to Saves/PSP; a real folder there is merged and kept aside.
link() {
	[ -L "$1" ] && [ "$(readlink "$1")" = "$STICK" ] && return 0
	mkdir -p "$(dirname "$1")" || return 1
	if [ -L "$1" ]; then
		rm -f "$1" || return 1
	elif [ -e "$1" ]; then
		merge "$1"
		mv "$1" "$1.old.$(date +%s)" || return 1
	fi
	ln -s "$STICK" "$1"
}

# unseeded F: a shipped settings file is not on the card yet, or a power cut left it empty there.
# Until it is copied, nothing else is written in its place: it would keep the shipped one out.
unseeded() {
	[ ! -s "$STICK/SYSTEM/$1" ] && [ -s "$DIR/PSP/SYSTEM/$1" ]
}

# seed F: copies it whole. New controls get slot's shortcuts again, whatever the marker says.
seed() {
	rm -rf "$STICK/SYSTEM/$1.new"
	cp "$DIR/PSP/SYSTEM/$1" "$STICK/SYSTEM/$1.new" || return 1
	[ "$1" != controls.ini ] || rm -f "$STICK/SYSTEM/slot-shortcuts" || return 1
	mv -f "$STICK/SYSTEM/$1.new" "$STICK/SYSTEM/$1"
}

memstick() {
	mkdir -p "$STICK/SYSTEM" "$STICK/SAVEDATA" "$STICK/PPSSPP_STATE" || return 1
	rm -rf "$PIECE" # left by a power cut
	for f in ppsspp.ini controls.ini; do
		# A copy that fails never stops the link below: without it the game has no saves.
		! unseeded "$f" || seed "$f" || rm -f "$STICK/SYSTEM/$f.new"
	done
	[ -d "$DIR/PSP" ] && merge "$DIR/PSP"
	# Once per card (the marker): on a read-only console the saves stay there too, and a save the
	# player deletes later on the card must not come back. The marker waits until every save
	# left on the console is also on the card, as a file: one that could not be moved (card full,
	# a folder in its place...) or a console that could not be read whole is tried again next
	# time. A name on two lines, which merge leaves there, is not waited for. Never stops the link
	# below.
	vmark="$STICK/SYSTEM/vendor-merged"
	if [ ! -e "$vmark" ] && [ -d "$VENDOR/PSP" ] && [ ! -L "$VENDOR/PSP" ]; then
		merge "$VENDOR/PSP"
		if left="$(cd "$VENDOR/PSP" && find . -type f ! -path './SYSTEM/*' ! -path "*$NL*")" \
			&& [ -z "$(printf '%s\n' "$left" | while IFS= read -r f; do
				[ -f "$STICK/$f" ] || echo "$f"
			done)" ]; then
			date '+%F %T' > "$vmark"
		else
			echo "memory stick: some saves stayed in $VENDOR/PSP, tried again next time"
		fi
		[ -z "$(cd "$VENDOR/PSP" && find . -type f ! -path './SYSTEM/*' -path "*$NL*")" ] \
			|| echo "memory stick: a name on two lines stays in $VENDOR/PSP"
	fi
	link "$XDGH/ppsspp/PSP"
}
if memstick; then
	echo "memory stick: $XDGH/ppsspp/PSP -> $STICK"
else
	echo "memory stick: could not point PPSSPP at $STICK"
fi

# PPSSPP, and Floppy's pause menu in it, speak the language picked in Floppy. Settings that are
# shipped but could not be copied above are left for the next launch to copy.
ini="$STICK/SYSTEM/ppsspp.ini"
if ! unseeded ppsspp.ini; then
	sh "$SYS/external/psp-language.sh" "$SD/Config/slot.state" "$ini"
fi

# The way back to slot: leaving the game from the pause menu quits PPSSPP.
# PPSSPP writes its ini with a BOM, hence no ^ before [General].
if [ -f "$ini" ]; then
	if grep -q '^PauseMenuExitsEmulator' "$ini"; then
		sed -i 's/^\(PauseMenuExitsEmulator = \)[A-Za-z]*/\1True/' "$ini"
	else
		sed -i '/\[General\]/a PauseMenuExitsEmulator = True' "$ini"
	fi
fi

look() {
	sed -n "s/^$1=//p" "$SD/Config/slot.state" 2> /dev/null | tail -n 1 | tr -d '\r'
}
# outrun STATE: its game has saved since. PPSSPP judges the same way, and deletes it then.
outrun() {
	id="${1##*/}"
	id="${id%%_*}"
	[ -n "$id" ] || return 0
	for f in "$STICK/SAVEDATA/$id"*/*; do
		[ -f "$f" ] && [ "$f" -nt "$1" ] && return 0
	done
	return 1
}

# set_aside: every state outrun goes, whole, where slot keeps what gives way to a save, under the
# names slot gives there. Only renamed, which takes no room: refused, it stays where it is.
# ponytail: none of them is ever cleared, one per game played on without it.
set_aside() {
	refused=0
	for s in "$STICK/PPSSPP_STATE/"*.floppy-resume.ppst; do
		[ -f "$s" ] && outrun "$s" || continue
		now="$(date -u '+%F %s')"
		at="$SD/Backups/saves/${now% *}/Saves/PSP/PPSSPP_STATE"
		to="$at/${s##*/}"
		n="${now#* }"
		while [ -e "$to" ]; do
			to="$at/${s##*/}.$n"
			n=$((n + 1))
		done
		if mkdir -p "$at" && mv "$s" "$to"; then
			echo "resume: older than its save, set aside: $to"
		else
			echo "resume: could not be set aside, left in place: $s"
			refused=1
		fi
	done
	return "$refused"
}

# Floppy's menu is PPSSPP's pause menu. Resuming where Eject left the game is opted into per card,
# and follows Floppy's own "resume on insert" setting too. With resume on, Eject writes Floppy's
# own state for the game (<game>.floppy-resume.ppst, apart from the player's slots) and the next
# launch loads it once. With resume off, those states go: one left from before must never be
# resumed after the game was played on from its own saves.
# In hardcore nothing is resumed nor written to resume from, as on the other consoles: PPSSPP, which
# would delete the state, is told resume is off, and the state is set aside once the game has saved
# past it. Out of hardcore too, PPSSPP is not let at one that should be aside and is not.
FLOPPY_HARDCORE="$(look ra_hardcore)"
FLOPPY_PSP_RESUME_STATE=0
if [ -f "$SD/Config/psp-resume-state" ] \
	&& grep -qx 'resume_insert=1' "$SD/Config/slot.state" 2> /dev/null; then
	FLOPPY_PSP_RESUME_STATE=1
fi
if [ "$FLOPPY_HARDCORE" = 1 ]; then
	FLOPPY_PSP_RESUME_STATE=0
	set_aside
elif [ "$FLOPPY_PSP_RESUME_STATE" = 1 ]; then
	set_aside || FLOPPY_PSP_RESUME_STATE=0
else
	rm -f "$STICK/PPSSPP_STATE/"*.floppy-resume.ppst
fi
export FLOPPY_PSP_RESUME_STATE

# What the menu takes from Floppy: its bar, its battery, its clock (on the player's city), and the
# game slot left a picture of, seated in the menu's slot.
FLOPPY_APPEARANCE="$(look appearance)"
FLOPPY_BATTERY="$(look battery_display)"
FLOPPY_CLOCK_24H="$(look clock_24h)"
FLOPPY_GAME_PICTURE="${SLOT_RUN:-/run}/slot-game.png"
[ -f "$FLOPPY_GAME_PICTURE" ] || FLOPPY_GAME_PICTURE=""
export FLOPPY_APPEARANCE FLOPPY_BATTERY FLOPPY_CLOCK_24H FLOPPY_GAME_PICTURE
# Floppy's hardcore mode, and the game's RetroAchievements slot left: nothing of the account is in
# that file, and PPSSPP asks nobody else. What is earned goes to the card, for slot to send.
FLOPPY_ACHIEVEMENTS="${SLOT_RUN:-/run}/slot-achievements"
[ -f "$FLOPPY_ACHIEVEMENTS" ] || FLOPPY_ACHIEVEMENTS=""
export FLOPPY_HARDCORE FLOPPY_ACHIEVEMENTS
[ -z "${SLOT_TZ:-}" ] || export TZ="$SLOT_TZ"

# Save, load and fast-forward sit on the keys picked in Floppy.
keys="$STICK/SYSTEM/controls.ini"
if [ -f "$keys" ] && ! unseeded controls.ini; then
	sh "$SYS/external/psp-shortcuts.sh" "$SD/Config/shortcuts.txt" "$keys" "$STICK/SYSTEM/slot-shortcuts" \
		|| echo "controls: could not map Floppy's shortcuts"
fi

# PPSSPP's French leaves its pause menu's undo buttons in English. Both assets folders: a card
# may still have only the older one.
for lang in "$DIR/assets-1.20.4/lang/fr_FR.ini" "$DIR/assets/lang/fr_FR.ini"; do
	if [ -f "$lang" ] && grep -q '^Undo last load = Undo last load' "$lang"; then
		sed -i -e 's/^Undo last load = Undo last load.*/Undo last load = Annuler chargement/' \
			-e 's/^Undo last save = Undo last save.*/Undo last save = Annuler sauvegarde/' \
			-e 's/^State load undone = State load undone.*/State load undone = Chargement annulé/' "$lang"
	fi
done

# slot's LCD 1x and LCD PSP filters on the PSP too: they ship as PPSSPP shaders (PPSSPP reads
# custom ones from the memory stick's PSP/shaders). Another filter in Floppy leaves PPSSPP's
# own choice alone, unless it was one of Floppy's LCD filters.
if [ -d "$SYS/external/ppsspp-shaders" ] && mkdir -p "$STICK/shaders"; then
	cp -f "$SYS/external/ppsspp-shaders/"* "$STICK/shaders/" 2> /dev/null
fi
state="$SD/Config/slot.state"
shader="$(sed -n 's/^video_PSP=\([^,]*\),.*/\1/p' "$state" 2> /dev/null)"
if [ -z "$shader" ]; then
	shader="$(sed -n 's/^shader_ps1=//p' "$state" 2> /dev/null)"
fi
game_filter="${SLOT_GAME_FILTER:-}"
case "$game_filter" in
off|lcd1x|lcd1x_psp) shader="$game_filter" ;;
*) game_filter="" ;;
esac
case "$shader" in
lcd1x) post=SlotLcd1x ;;
lcd1x_psp) post=SlotLcdPsp ;;
*) post=Off ;;
esac
filter_pending="$ini.floppy-filter.pending"
restore_game_filter() {
	[ -f "$filter_pending" ] || return 0
	filter_applied="$(sed -n 1p "$filter_pending")"
	case "$filter_applied" in
	Off|SlotLcd1x|SlotLcdPsp)
		if [ -f "$ini" ] && grep -qx "PostShader1 = $filter_applied" "$ini"; then
			# Preserve any filter the player changed inside PPSSPP.
			previous_post="$(sed -n 2p "$filter_pending")"
			filter_tmp="$ini.floppy-filter.$$"
			if ! PREVIOUS_POST="$previous_post" awk '
				/^PostShader1 = / {
					if (ENVIRON["PREVIOUS_POST"] != "") print "PostShader1 = " ENVIRON["PREVIOUS_POST"]
					next
				}
				{ print }
			' "$ini" > "$filter_tmp" || ! mv -f "$filter_tmp" "$ini"; then
				rm -f "$filter_tmp"
				return 1
			fi
		fi
		;;
	esac
	rm -f "$filter_pending"
}
restore_game_filter || echo "filter: could not restore previous settings"
if [ -f "$ini" ] && ! unseeded ppsspp.ini; then
	now="$(sed -n 's/^PostShader1 = //p' "$ini" | head -n 1)"
	filter_ready=1
	if [ -n "$game_filter" ]; then
		filter_tmp="$filter_pending.$$"
		if [ -e "$filter_pending" ] || ! printf '%s\n%s\n' "$post" "$now" > "$filter_tmp" || ! mv -f "$filter_tmp" "$filter_pending"; then
			rm -f "$filter_tmp"
			filter_ready=0
		fi
	fi
	if [ "$filter_ready" -eq 1 ] && { [ -n "$game_filter" ] || [ "$post" != Off ] || [ "$now" = SlotLcd1x ] || [ "$now" = SlotLcdPsp ]; }; then
		if grep -q '^PostShader1 = ' "$ini"; then
			sed -i "s/^PostShader1 = .*/PostShader1 = $post/" "$ini"
		elif grep -q '\[PostShaderList\]' "$ini"; then
			sed -i "/\[PostShaderList\]/a PostShader1 = $post" "$ini"
		else
			printf '[PostShaderList]\nPostShader1 = %s\n' "$post" >> "$ini"
		fi
		echo "filter: $post, as configured in Floppy"
	fi
fi

# The lab (tools/LAB.md): with SSH on, WiFi is brought back while PPSSPP runs, so it can be
# followed live. slot lets WiFi go as soon as a game goes in, and nothing else needs it here.
# In the background: joining and the DHCP lease take up to half a minute, PPSSPP need not wait.
# Told to stop, it stops what brings WiFi up, and gives it eight seconds at most: see port.sh.
lab=""
if [ -s "$SD/Config/ssh/authorized_keys" ] && [ -f "$SD/Config/wifi.conf" ] \
	&& [ -z "${AGS_NO_LAB:-}" ]; then
	(
		read -r me _ < /proc/self/stat
		mine() { grep -q "^PPid:[[:space:]]*$me\$" "/proc/$1/status" 2> /dev/null; }
		since() { cut -d. -f1 /proc/uptime; }
		trap 'p=$!
			mine "$p" && kill "$p" 2> /dev/null
			end=$(($(since) + 8))
			while mine "$p"; do
				[ "$(since)" -lt "$end" ] || {
					kill -9 "$p" 2> /dev/null
					break
				}
				sleep 0.25 2> /dev/null || sleep 1
			done
			exit 1' TERM
		sh "$SYS/slotlink.sh" wifi start "$SD/Config/wifi.conf" > /dev/null 2>&1 &
		if wait "$!"; then
			"${AGS_UDHCPC:-/sbin/udhcpc}" -i wlan0 -S -t 5 -T 7 -b -p /run/udhcpc.wlan0.pid > /dev/null 2>&1 &
			wait "$!"
			echo "lab: WiFi up for SSH while PPSSPP runs"
		else
			echo "lab: could not bring WiFi up"
		fi
	) &
	lab=$!
fi

gov=/sys/devices/system/cpu/cpufreq/policy0/scaling_governor
was="$(cat "$gov" 2>/dev/null)"
{ echo performance > "$gov"; } 2>/dev/null

run() {
	echo "$(date '+%F %T') PPSSPP (${2}): $ROM"
	if [ "$DIR" = /mnt/sdcard/System/PPSSPP ]; then
		LD_LIBRARY_PATH="$1" ./PPSSPPSDL "$ROM"
	else
		# The card is elsewhere: the loader is named by hand (assets may then go unfound).
		"$DIR/lib/ld-linux-aarch64.so.1" --library-path "$DIR/lib${1:+:$1}" ./PPSSPPSDL "$ROM"
	fi
}

# A PPSSPP that could not start is gone within seconds; one that ran a game is not.
tries=""
[ -f lib/gl/libmali.so.0 ] && tries="$DIR/lib/gl"
code=1
for gl in $tries system; do
	path="$gl"
	[ "$gl" = system ] && path=""
	start="$(date +%s)"
	run "$path" "${gl##*/}"
	code=$?
	took=$(($(date +%s) - start))
	echo "PPSSPP exited $code after ${took}s"
	[ "$code" -eq 0 ] || [ "$took" -ge 8 ] && break
done
# This game's, never the next one's.
[ -z "$FLOPPY_ACHIEVEMENTS" ] || rm -f "$FLOPPY_ACHIEVEMENTS"
# What this hardcore game has saved past.
[ "$FLOPPY_HARDCORE" != 1 ] || set_aside
# The state Eject has just written, or the one set aside, on the card before anyone turns the
# console off. Not waited for.
[ "$FLOPPY_PSP_RESUME_STATE" != 1 ] && [ "$FLOPPY_HARDCORE" != 1 ] || $SYNC > /dev/null 2>&1 &
restore_game_filter || echo "filter: could not restore previous settings"
if [ "$code" -ne 0 ] && [ "$took" -lt 8 ]; then
	echo "PPSSPP could not start: slot plays PSP games on its own core until System/PPSSPP/broken is deleted"
	echo "$(date '+%F %T') exit $code" > "$DIR/broken"
fi

[ -n "$made" ] && rm -f $made
# As in port.sh: a lab that ended was waited for along with PPSSPP, and its number may be another's.
ours() { [ -n "$1" ] && grep -q "^PPid:[[:space:]]*$$\$" "/proc/$1/status" 2> /dev/null; }
if [ -n "$lab" ]; then
	ours "$lab" && kill "$lab" 2> /dev/null
	wait "$lab" 2> /dev/null
	sh "$SYS/slotlink.sh" wifi stop > /dev/null 2>&1
fi
[ -n "$was" ] && { echo "$was" > "$gov"; } 2>/dev/null
exit "$code"
