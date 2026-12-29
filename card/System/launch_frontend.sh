#!/bin/sh
SD="${SLOT_ROOT:-/mnt/sdcard}"
SYS="$SD/System"
RUN="${AGS_RUN:-/run}"
LOGS="$SD/Logs"
SESSION_MAX=65536
NEW="$SD/System.new"
SPLASH="${AGS_SPLASH:-/usr/bin/baseos-splash}"
MV="${AGS_MV:-mv}"
HOLD="${AGS_HOLD:-2}"
SYNC="${AGS_SYNC:-sync}"
LOADER="${AGS_LOADER:-/lib/ld-linux-aarch64.so.1}"
export SLOT_ROOT="$SD"
export SLOT_RUN="$RUN"

mkdir -p "$LOGS" 2>/dev/null
for f in slot.log slot.log.1 slot-session.log slot-session.log.1 slot-card.log ags-shutdown-trace.log input-trace.log; do
	[ -f "$SD/$f" ] && mv -f "$SD/$f" "$LOGS/$f"
done
[ -d "$SD/crash" ] && [ ! -e "$LOGS/crash" ] && mv "$SD/crash" "$LOGS/crash"

[ $(wc -c < "$LOGS/slot-session.log" 2>/dev/null || echo 0) -gt "$SESSION_MAX" ] \
	&& mv -f "$LOGS/slot-session.log" "$LOGS/slot-session.log.1"

log() {
	echo "$(date '+%F %T') $*" >> "$LOGS/slot-session.log" 2>/dev/null
}

now() {
	cut -d' ' -f1 /proc/uptime 2>/dev/null || date +%s
}

shown=
say() {
	if [ -n "$shown" ]; then
		left="$(awk -v a="$shown" -v b="$(now)" -v h="$HOLD" \
			'BEGIN { l = h - (b - a); if (l > 0) printf "%.2f", l; else print 0 }')"
		[ "$left" = 0 ] || sleep "$left"
	fi
	"$SPLASH" --important -1 "$1" 2>/dev/null
	shown="$(now)"
}

# Floppy: the version before an update waits in System.prev until the new one has proved itself.
# files/ is that System, manifest its list, versions "from" and "to", and trial how many times
# the new version was started without saying it runs (slot removes trial once it does), or
# "back" while the old one is being put back, "back again" when that got stuck and the copy goes
# on to serve the update staged since. No copy, no trial: slot just starts, as it always did.
OLD="$SD/System.prev"
KEPT="$OLD/files"
TRIAL="$OLD/trial"
saving=

parent() {
	case "$1" in
	*/*) [ -d "${1%/*}" ] || mkdir -p "${1%/*}" ;;
	esac
}

# Moves file $2 of folder $1 into System.
put() {
	[ -e "$1/$2" ] || return 0
	parent "$SYS/$2" && $MV -f "$1/$2" "$SYS/$2"
}

# Moves file $1 of System into the copy.
keep() {
	[ -e "$SYS/$1" ] && [ ! -e "$KEPT/$1" ] || return 0
	parent "$KEPT/$1" && $MV -f "$SYS/$1" "$KEPT/$1"
}

swap() {
	[ -e "$NEW/$1" ] || return 0
	if [ -n "$saving" ] && ! keep "$1"; then
		log "update: could not keep the old $1, going on without a copy"
		drop_copy
	fi
	put "$NEW" "$1" && return 0
	[ -z "$saving" ] || [ -e "$SYS/$1" ] || $MV -f "$KEPT/$1" "$SYS/$1" \
		|| log "update: could not put the old $1 back"
	return 1
}

drop_copy() {
	saving=
	rm -f "$NEW/.saving" "$TRIAL"
	rm -rf "$OLD"
}

# Whether the list $1 names what BaseOS and this script cannot do without.
sound() {
	grep -qxF slot "$1" 2>/dev/null && grep -qxF launch_frontend.sh "$1" 2>/dev/null
}

# Takes out of System every file the list $1 does not name. slot and its launcher stay whatever
# the list says, and a list that cannot be read takes nothing out.
purge() {
	[ -r "$1" ] || log "cannot read $1, nothing taken out of System"
	(cd "$SYS" && find . -type f) | sed 's|^\./||' | while IFS= read -r f; do
		case "$f" in
		slot | launch_frontend.sh) continue ;;
		esac
		grep -qxF -e "$f" "$1" 2>/dev/null
		[ $? -eq 1 ] || continue
		if [ -n "$saving" ] && ! keep "$f"; then
			log "update: could not keep the old $f, the copy is not whole"
			continue
		fi
		rm -f "$SYS/$f"
	done
	find "$SYS" -mindepth 1 -type d -empty -delete 2>/dev/null
}

version() {
	v="$(sed -n "$1p" "$2" 2>/dev/null)"
	case "$v" in
	"" | *[!0-9.]*) echo unknown ;;
	*) echo "$v" ;;
	esac
}

set_trial() {
	echo "$1" > "$TRIAL.tmp" || return 1
	$SYNC
	$MV -f "$TRIAL.tmp" "$TRIAL" || return 1
	$SYNC
}

# A rollback got stuck: System is half the bad version, and only the copy is good. It stays the
# copy. keep() gives it back the files System already had, and leaves the ones still in it.
reuse_copy() {
	if [ ! -e "$KEPT/launch_frontend.sh" ]; then
		cp "$SYS/launch_frontend.sh" "$OLD/launcher" && $MV -f "$OLD/launcher" "$KEPT/launch_frontend.sh" \
			|| log "update: the copy has no launcher, it cannot be put back"
	fi
	printf '%s\n%s\n' "$(version 1 "$OLD/versions")" "$to" > "$OLD/versions.tmp" \
		&& $MV -f "$OLD/versions.tmp" "$OLD/versions" || log "update: could not note the versions"
	if set_trial "back again" && echo saving > "$NEW/.saving"; then
		$SYNC
		log "update: keeping the copy of $(version 1 "$OLD/versions")"
		return 0
	fi
	log "update: could not keep the old version, going on without a copy"
	return 1
}

# Files are renamed into the copy, so it takes no room and no time. Only launch_frontend.sh is
# doubled: BaseOS must find one at any moment.
start_copy() {
	[ -f "$NEW/.saving" ] && [ -s "$OLD/manifest" ] && return 0
	case "$(cat "$TRIAL" 2>/dev/null)" in
	back*) sound "$OLD/manifest" && { reuse_copy; return; } ;;
	esac
	while IFS= read -r f; do
		if [ -n "$f" ] && [ ! -e "$NEW/$f" ]; then
			log "update: already half applied, going on without a copy"
			return 1
		fi
	done < "$NEW/.manifest"
	rm -rf "$OLD"
	if [ -e "$OLD" ]; then
		log "update: the copy from before will not go away, going on without one"
		return 1
	fi
	if mkdir -p "$KEPT" && (cd "$SYS" && find . -type f) > "$OLD/found" \
		&& sed 's|^\./||' "$OLD/found" > "$OLD/manifest" && sound "$OLD/manifest" \
		&& cp "$SYS/launch_frontend.sh" "$KEPT/launch_frontend.sh"; then
		[ ! -f "$NEW/.versions" ] || cp "$NEW/.versions" "$OLD/versions" \
			|| log "update: could not note the versions"
		$SYNC
		if echo saving > "$NEW/.saving"; then
			$SYNC
			return 0
		fi
	fi
	log "update: could not keep the old version, going on without a copy"
	return 1
}

apply_update() {
	[ -d "$NEW" ] || return 0
	if [ ! -s "$NEW/.manifest" ]; then
		log "discarded an unfinished update"
		rm -rf "$NEW"
		return 0
	fi
	if [ -f "$NEW/launch_frontend.sh" ] && ! /bin/sh -n "$NEW/launch_frontend.sh"; then
		log "discarded an update: its launcher is broken"
		if [ -f "$NEW/.saving" ] && sound "$OLD/manifest"; then
			saving=1
			undo launch_frontend.sh
			return 1
		fi
		rm -rf "$NEW"
		return 0
	fi
	to="$(version 2 "$NEW/.versions")"
	log "applying update $(version 1 "$NEW/.versions") -> $to"
	say "UPDATING SLOT"
	if start_copy; then saving=1; else drop_copy; fi
	while IFS= read -r f; do
		case "$f" in
		"" | slot | launch_frontend.sh) continue ;;
		esac
		swap "$f" || { undo "$f"; return 1; }
	done < "$NEW/.manifest"
	for f in slot launch_frontend.sh; do
		swap "$f" || { undo "$f"; return 1; }
	done
	$SYNC
	purge "$NEW/.manifest"
	if [ -n "$saving" ]; then
		case "$(cat "$TRIAL" 2>/dev/null)" in
		[0-3]) ;;
		*) set_trial 0 || log "update: could not start the trial of $to" ;;
		esac
	fi
	rm -f "$NEW/.manifest"
	$SYNC
	rm -rf "$NEW"
	$SYNC
	log "update applied: $to"
	say "UPDATE COMPLETE"
	if [ -e "$NEW/.manifest" ]; then
		log "update: could not clear System.new"
		return 1
	fi
	exec /bin/sh "$SYS/launch_frontend.sh"
}

# $1 would not move: System is half new. With a copy the old version goes back whole, and the
# update is offered again. Without one System.new waits for the next start, as it always did.
undo() {
	log "update: could not move $1"
	say "UPDATE FAILED"
	[ -n "$saving" ] || return 0
	saving=
	log "update: putting $(version 1 "$OLD/versions") back"
	set_trial back && restore || log "update: could not put the old version back"
}

whole_copy() {
	[ -s "$KEPT/slot" ] && [ -s "$KEPT/launch_frontend.sh" ] && sound "$OLD/manifest" || return 1
	while IFS= read -r f; do
		[ -e "$KEPT/$f" ] || return 1
	done < "$OLD/manifest"
}

# Puts the copy back in System. Safe to run again after a power cut, as long as trial says "back".
restore() {
	# Only the update this copy was made for: one staged since may be the way out.
	if [ -f "$NEW/.saving" ]; then
		rm -f "$NEW/.manifest"
		if [ -e "$NEW/.manifest" ]; then
			log "rollback: could not clear System.new"
			return 1
		fi
		$SYNC
		rm -rf "$NEW"
	fi
	while IFS= read -r f; do
		case "$f" in
		"" | slot | launch_frontend.sh) continue ;;
		esac
		put "$KEPT" "$f" || { log "rollback: could not move $f"; return 1; }
	done < "$OLD/manifest"
	for f in slot launch_frontend.sh; do
		put "$KEPT" "$f" || { log "rollback: could not move $f"; return 1; }
	done
	$SYNC
	purge "$OLD/manifest"
	$SYNC
	rm -f "$TRIAL"
	$SYNC
	if [ -e "$TRIAL" ]; then
		log "rollback: could not clear the trial"
		return 1
	fi
	rm -rf "$OLD"
	log "rollback: done"
}

# A rollback the power cut goes on before anything else.
finish_rollback() {
	case "$(cat "$TRIAL" 2>/dev/null)" in
	back) ;;
	"back again") [ ! -s "$NEW/.manifest" ] || return 0 ;;
	*) return 0 ;;
	esac
	if [ ! -s "$OLD/manifest" ]; then
		log "rollback: the list of the old version is gone, staying on this one"
		rm -f "$TRIAL"
		return 0
	fi
	log "rollback: going on"
	say "RESTORING LAST VERSION"
	restore && exec /bin/sh "$SYS/launch_frontend.sh"
}

# Counts this start. slot is given three; the next one goes back.
check_trial() {
	[ -f "$TRIAL" ] || return 0
	case "$(cat "$TRIAL" 2>/dev/null)" in
	0) next=1 ;;
	1)
		next=2
		cp "$LOGS/slot.log" "$LOGS/slot-update.log" || log "update: could not keep slot.log"
		;;
	2) next=3 ;;
	back*) return 0 ;;
	3)
		if ! whole_copy; then
			log "rollback: the copy is not whole, staying on this version"
			rm -f "$TRIAL"
			return 0
		fi
		to="$(version 2 "$OLD/versions")"
		log "rollback: $to did not start in 3 tries, back to $(version 1 "$OLD/versions")"
		say "RESTORING LAST VERSION"
		if [ "$to" = unknown ]; then
			log "rollback: no version noted, none set aside"
		else
			mkdir -p "$SD/Config" && echo "$to" > "$SD/Config/update-rejected" \
				|| log "rollback: could not set $to aside"
		fi
		set_trial back || { log "rollback: could not begin"; return 1; }
		restore && exec /bin/sh "$SYS/launch_frontend.sh"
		return
		;;
	*)
		log "update: unreadable trial, counting again"
		next=1
		;;
	esac
	set_trial "$next" || log "update: could not count this start"
}

finish_rollback
apply_update
check_trial

pid="$(cat "$RUN/slot-led.pid" 2>/dev/null)"
if [ -z "$pid" ] || [ ! -d "/proc/$pid" ]; then
	sh "$SYS/led.sh" once
	sh "$SYS/led.sh" loop > /dev/null 2>&1 &
	echo $! > "$RUN/slot-led.pid"
fi

pid="$(cat "$RUN/slot-lid.pid" 2>/dev/null)"
if [ -z "$pid" ] || [ ! -d "/proc/$pid" ]; then
	sh "$SYS/lid.sh" loop > /dev/null 2>&1 &
	echo $! > "$RUN/slot-lid.pid"
fi

echo "|/bin/sh $SYS/coresave.sh %p %s %e %t" > /proc/sys/kernel/core_pattern 2>/dev/null

[ -f "$RUN/slotlink.session" ] && sh "$SYS/slotlink.sh" link down > /dev/null 2>&1
[ -f "$RUN/slotwifi.on" ] && sh "$SYS/slotlink.sh" wifi stop > /dev/null 2>&1

logo="$SD/Config/bootlogo.bmp"
[ -f "$logo" ] || logo="$SYS/bootlogo.bmp"
if [ -f "$logo" ] && ! cmp -s "$logo" "$SD/Cache/bootlogo.installed"; then
	log "installing boot logo"
	say "INSTALLING BOOT LOGO"
	"$LOADER" "$SYS/slot" --install-bootlogo >> "$LOGS/slot-session.log" 2>&1
fi

# Floppy: SSH for live debugging, only when Config/ssh/authorized_keys is on the card.
[ -f "$SYS/dev/ssh.sh" ] && sh "$SYS/dev/ssh.sh" > /dev/null 2>&1

# Floppy: a game slot handed to another emulator (a PSP game to Anbernic's PPSSPP).
# slot left a note and stepped aside; the game runs here, then slot starts again below.
ext="$RUN/slot-external"
if [ -f "$ext" ]; then
	kind="$(sed -n 1p "$ext")"
	rom="$(sed -n 2p "$ext")"
	filter="$(sed -n 3p "$ext")"
	zone="$(sed -n 4p "$ext")"
	rm -f "$ext"
	case "$kind" in
	*[!a-z0-9]* | "") log "external: ignored a note for '$kind'" ;;
	*)
		if [ -f "$SYS/external/$kind.sh" ]; then
			log "external $kind: $rom"
			SLOT_GAME_FILTER="$filter" SLOT_TZ="$zone" sh "$SYS/external/$kind.sh" "$rom" >> "$LOGS/external.log" 2>&1
			log "external $kind: back ($?)"
		fi
		;;
	esac
fi

[ -f "$LOGS/slot.log" ] && mv -f "$LOGS/slot.log" "$LOGS/slot.log.1"
log "exec $SYS/slot"

exec "$LOADER" "$SYS/slot" > "$LOGS/slot.log" 2>&1
