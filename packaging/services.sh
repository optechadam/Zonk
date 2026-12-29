#!/bin/sh
# Turns on and starts Zonk's services after the package is installed:
# packaging/services.sh enable [<version it updates>], then packaging/services.sh start
#
# A first install turns on all of them. An update leaves each service that was there before as it
# is, so one a teacher turned off stays off, and turns on only one that is new. Debian's
# deb-systemd-helper keeps track of which ones the package turned on; postrm tells it to forget them
# when the package is purged.
#
# Starting starts again each service that is turned on or running, and leaves one that is turned
# off and stopped as it is.
set -eu

action=$1 old=${2:-}
services="zonk-name.service zonk-strip.service zonk.service"

# Says nothing unless it fails.
helper() {
    said=$(deb-systemd-helper "$@" 2>&1) || {
        echo "$said" >&2
        return 1
    }
}

case $action in
enable)
    # Versions from before this script didn't keep track, so there's no note of Zonk itself. On an
    # update from one of those, each service it had is left as it is. The helper came in 0.4.0, and
    # the others were always there.
    untracked=no
    if [ -n "$old" ] && ! deb-systemd-helper debian-installed zonk.service; then
        untracked=yes
    fi
    for service in $services; do
        if [ "$untracked" = yes ] &&
            { [ "$service" != zonk-strip.service ] || dpkg --compare-versions "$old" ge 0.4.0; }; then
            helper update-state "$service"
        # Also true of a service it hasn't seen, so a new one is turned on.
        elif deb-systemd-helper --quiet was-enabled "$service"; then
            helper enable "$service"
        else
            # Turned off: only notes that it is there.
            helper update-state "$service"
        fi
    done
    ;;
start)
    # The helper first, so an update's Zonk finds the helper of the same version.
    deb-systemd-invoke restart zonk-strip.service ||
        echo "The helper for LED strips didn't start. To see why, run: sudo journalctl -u zonk-strip"
    deb-systemd-invoke restart zonk.service || true
    if systemctl --quiet is-active zonk.service; then
        echo "Zonk is running. On this Pi, open http://localhost in a web browser."
    elif ! systemctl --quiet is-enabled zonk.service; then
        echo "Zonk is turned off, so it was left off. To turn it on, run: sudo systemctl enable --now zonk"
    else
        echo "Zonk didn't start. To see why, run: sudo journalctl -u zonk"
    fi
    ;;
*)
    echo "Use: services.sh enable [<version it updates>], or services.sh start" >&2
    exit 2
    ;;
esac
