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

# Read, rewrite and check the same section. Strip BOM and CR only for comparison.
settings() { # ACTION FILE SECTION KEY [VALUE]
	awk -v action="$1" -v bom="$(printf '\357\273\277')" -v section="[$3]" -v key="$4" -v value="$5" '
		{
			line = $0
			sub("^" bom, "", line)
			sub(/\r$/, "", line)
		}
		line ~ /^\[[^]]*\]$/ {
			inside = line == section && !done
			if (inside) {
				done = 1
				if (action == "write") {
					print
					print key " = " value (/\r$/ ? "\r" : "")
				}
				next
			}
		}
		inside && $0 ~ "^" key " *=" {
			if (action == "read") {
				sub("^" key " *= *", "", line)
				print line
				exit
			}
			next
		}
		action != "read" { print }
		END { if (action == "write" && !done) print section "\n" key " = " value }
	' "$2"
}

now() { settings read "$3" "$1" "$2" 2> /dev/null; }

put() { # SECTION KEY VALUE
	[ "$(now "$1" "$2" "$ini")" = "$3" ] && return 0
	if [ -f "$ini" ] && { [ ! -w "$ini" ] || [ "$((0$(stat -c %a "$ini") & 0222))" -eq 0 ]; }; then
		echo "language: read-only settings: $ini" >&2
		return 1
	fi
	new="$ini.floppy-language"
	[ -f "$ini" ] && old="$ini" || old=/dev/null
	if settings write "$old" "$1" "$2" "$3" > "$new" && [ "$(now "$1" "$2" "$new")" = "$3" ] \
		&& [ "$(settings others "$new" "$1" "$2")" = "$(settings others "$old" "$1" "$2")" ] \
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
[ "$game" = -1 ] && [ -z "$(now SystemParam GameLanguage "$ini")" ] && exit 0
put SystemParam GameLanguage "$game"
