#!/bin/sh
# Keeps socket D5 quiet while the Pi starts: packaging/quiet-pins.sh add|remove <config.txt>
#
# The Pi pulls pins 0 to 8 up when it turns on, and D5 is pins 5 and 6. A buzzer there sounds,
# and a light there glows, until Zonk takes the pins. The firmware reads this file long before
# that, so it can pull them down instead. A pull, not a low output: a button pressed on D5 would
# short a pin that's driven low.
set -eu

action=$1 config=$2
mark="# Zonk: keeps socket D5 quiet while the Pi starts. To stop it, put # in front of the next line."
line="gpio=5,6=pd"

[ -f "$config" ] || exit 0
case $action in
add)
    # Once only, so a teacher who turns it off keeps it off.
    grep -qxF "$mark" "$config" && exit 0
    # Lines after a section such as [pi5] are only for that model.
    [ -z "$(tail -c 1 "$config")" ] || echo >> "$config"
    printf '\n[all]\n%s\n%s\n' "$mark" "$line" >> "$config"
    ;;
remove)
    grep -qxF "$mark" "$config" || exit 0
    kept=$(mktemp "$config.XXXXXX")
    # The mark, the setting after it, and the [all] and empty line before them.
    awk -v mark="$mark" '
        { lines[NR] = $0 }
        $0 == mark { at = NR }
        END {
            skip_from = at; skip_to = at
            if (at > 1 && lines[at - 1] == "[all]") skip_from = at - 1
            if (skip_from > 1 && lines[skip_from - 1] == "") skip_from--
            if (at < NR && lines[at + 1] ~ /^#?gpio=5,6=pd$/) skip_to = at + 1
            for (n = 1; n <= NR; n++) if (n < skip_from || n > skip_to) print lines[n]
        }' "$config" > "$kept"
    cat "$kept" > "$config"
    rm -f "$kept"
    ;;
*)
    echo "Use add or remove." >&2
    exit 2
    ;;
esac
