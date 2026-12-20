#!/bin/sh
# Settings Zonk adds to the Pi's config.txt: packaging/boot-config.sh add|remove <config.txt>
#
# Each one is added once, below a line that says what it is for, so a teacher who turns one off by
# putting # in front of it keeps it off. Removing takes out only what was added.
#
# - D5 quiet: the Pi pulls pins 0 to 8 up when it turns on, and D5 is pins 5 and 6. A buzzer there
#   sounds, and a light there glows, until Zonk takes the pins. The firmware reads this file long
#   before that, so it can pull them down instead. A pull, not a low output: a button pressed on D5
#   would short a pin that's driven low.
# - Servo: the Pi's own PWM on pin 12, the PWM socket's first pin, sends a servo a steady pulse.
#   It takes that pin for good, and works from the next start.
set -eu

action=$1 config=$2

quiet_mark="# Zonk: keeps socket D5 quiet while the Pi starts. To stop it, put # in front of the next line."
quiet_line="gpio=5,6=pd"
pwm_mark="# Zonk: lets a servo use the PWM socket. To stop it, put # in front of the next line."
pwm_line="dtoverlay=pwm,pin=12,func=4"

# Adds a setting once. Says whether it was added.
add() {
    grep -qxF "$1" "$config" && return 1
    # Lines after a section such as [pi5] are only for that model.
    [ -z "$(tail -c 1 "$config")" ] || echo >> "$config"
    printf '\n[all]\n%s\n%s\n' "$1" "$2" >> "$config"
}

# Takes out a setting that was added: the mark, the setting after it, turned off or not, and the
# [all] and empty line before them.
remove() {
    grep -qxF "$1" "$config" || return 0
    kept=$(mktemp "$config.XXXXXX")
    awk -v mark="$1" -v line="$2" '
        { lines[NR] = $0 }
        $0 == mark { at = NR }
        END {
            skip_from = at; skip_to = at
            if (at > 1 && lines[at - 1] == "[all]") skip_from = at - 1
            if (skip_from > 1 && lines[skip_from - 1] == "") skip_from--
            if (at < NR && (lines[at + 1] == line || lines[at + 1] == "#" line)) skip_to = at + 1
            for (n = 1; n <= NR; n++) if (n < skip_from || n > skip_to) print lines[n]
        }' "$config" > "$kept"
    cat "$kept" > "$config"
    rm -f "$kept"
}

[ -f "$config" ] || exit 0
case $action in
add)
    add "$quiet_mark" "$quiet_line" || true
    if add "$pwm_mark" "$pwm_line"; then
        echo "Restart the Pi once, so a servo can use the PWM socket."
    fi
    ;;
remove)
    remove "$quiet_mark" "$quiet_line"
    remove "$pwm_mark" "$pwm_line"
    ;;
*)
    echo "Use add or remove." >&2
    exit 2
    ;;
esac
