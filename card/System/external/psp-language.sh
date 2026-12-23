#!/bin/sh
# Floppy: gives PPSSPP the language picked in Floppy. Called by psp.sh before each PSP game:
#
#   psp-language.sh SLOT_STATE PPSSPP_INI
#
# Only [General]'s Language changes, and the file is written only when it has to: a whole new
# copy, checked against the old one, takes its place. The rest is the player's.
state="$1"
ini="$2"
SYNC="${AGS_SYNC:-sync}"

# Floppy's own default is French (crates/slot-store/src/slot_state.rs). A language it would
# have and that is not mapped here is English: PPSSPP's names are those of its assets' lang/.
case "$(sed -n 's/^language=//p' "$state" 2> /dev/null | tail -n 1 | tr -d '\r')" in
fr | "") lang=fr_FR ;;
*) lang=en_US ;;
esac

# PPSSPP writes its ini with a BOM, hence no ^ before [General].
now="$(sed -n '/\[General\]/,/^\[/s/^Language *= *//p' "$ini" 2> /dev/null | head -n 1 | tr -d '\r')"
[ "$now" = "$lang" ] && exit 0

others() {
	grep -v -e '^Language *=' -e '\[General\]' "$1" 2> /dev/null
}

new="$ini.floppy-language"
[ -f "$ini" ] && old="$ini" || old=/dev/null
if awk -v lang="$lang" '
	/\[General\]/ && !done {
		print
		end = /\r$/ ? "\r" : ""
		print "Language = " lang end
		general = done = 1
		next
	}
	/^\[/ { general = 0 }
	general && /^Language *=/ { next }
	{ print }
	END { if (!done) print "[General]\nLanguage = " lang }
' "$old" > "$new" && grep -q "^Language = $lang" "$new" && [ "$(others "$new")" = "$(others "$old")" ] \
	&& $SYNC && mv -f "$new" "$ini"; then
	echo "language: $lang, as in Floppy"
else
	rm -f "$new"
	echo "language: could not give PPSSPP $lang"
	exit 1
fi
