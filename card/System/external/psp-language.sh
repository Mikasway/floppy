#!/bin/sh
# Floppy: gives PPSSPP the language picked in Floppy, and the games the one picked for them.
# Called by psp.sh before each PSP game:
#
#   psp-language.sh SLOT_STATE PPSSPP_INI
#
# Only [General]'s Language and [SystemParam]'s GameLanguage change, and the file is written only
# when it has to: a whole new copy, checked against the old one, takes its place. The rest is the
# player's.
state="$1"
ini="$2"
SYNC="${AGS_SYNC:-sync}"

picked() {
	sed -n "s/^$1=//p" "$state" 2> /dev/null | tail -n 1 | tr -d '\r'
}

# Floppy's own default is French (crates/slot-store/src/slot_state.rs). A language it would
# have and that is not mapped here is English: PPSSPP's names are those of its assets' lang/.
case "$(picked language)" in
fr | "") lang=fr_FR ;;
*) lang=en_US ;;
esac

# The PSP's own numbers. -1 is PPSSPP's language, so Floppy's.
case "$(picked game_language)" in
en) game=1 ;;
fr) game=2 ;;
es) game=3 ;;
de) game=4 ;;
it) game=5 ;;
*) game=-1 ;;
esac

# PPSSPP writes its ini with a BOM, hence no ^ before a section's name.
now() { # SECTION KEY
	sed -n "/\[$1\]/,/^\[/s/^$2 *= *//p" "$ini" 2> /dev/null | head -n 1 | tr -d '\r'
}

put() { # SECTION KEY VALUE
	[ "$(now "$1" "$2")" = "$3" ] && return 0
	others() {
		grep -v -e "^$key *=" -e "\[$section\]" "$1" 2> /dev/null
	}
	section="$1" key="$2"
	new="$ini.floppy-language"
	[ -f "$ini" ] && old="$ini" || old=/dev/null
	if awk -v section="[$1]" -v key="$2" -v value="$3" '
		index($0, section) && !done {
			print
			end = /\r$/ ? "\r" : ""
			print key " = " value end
			inside = done = 1
			next
		}
		/^\[/ { inside = 0 }
		inside && $0 ~ "^" key " *=" { next }
		{ print }
		END { if (!done) print section "\n" key " = " value }
	' "$old" > "$new" && grep -q "^$2 = $3" "$new" && [ "$(others "$new")" = "$(others "$old")" ] \
		&& $SYNC && mv -f "$new" "$ini"; then
		echo "language: $2 $3, as in Floppy"
	else
		rm -f "$new"
		echo "language: could not give PPSSPP $2 $3"
		return 1
	fi
}

put General Language "$lang" || exit 1
# Never written is -1 already.
[ "$game" = -1 ] && [ -z "$(now SystemParam GameLanguage)" ] && exit 0
put SystemParam GameLanguage "$game"
