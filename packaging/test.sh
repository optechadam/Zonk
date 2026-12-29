#!/bin/sh
# Checks the package without installing it: packaging/test.sh
set -eu

here=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "The package is wrong: $1" >&2
    exit 1
}

# Any program will do, because it isn't run.
"$here/build.sh" /bin/true 1.2.3 all "$work" > /dev/null
package=$work/zonk_1.2.3_all.deb
root=$work/root
dpkg-deb --raw-extract "$package" "$root"

[ "$(dpkg-deb --field "$package" Version)" = 1.2.3 ] || fail "the version isn't filled in"
! grep -q '@[A-Z]*@' "$root/DEBIAN/control" || fail "something isn't filled in"
[ "$(dpkg-deb --contents "$package" | grep -vc root/root)" = 0 ] || fail "not everything is root's"
for file in usr/bin/zonk etc/zonk/zonk.toml usr/lib/systemd/system/zonk-strip.service usr/share/zonk/settings.toml \
    usr/lib/sysusers.d/zonk.conf usr/share/doc/zonk/LICENSE usr/share/doc/zonk/copyright \
    usr/share/doc/zonk/fonts/Rubik-OFL.txt; do
    [ -f "$root/$file" ] || fail "$file is missing"
done
while read -r file; do
    [ -f "$root/$file" ] || fail "$file should survive an update, but isn't there"
done < "$root/DEBIAN/conffiles"
for script in postinst prerm postrm; do
    sh -n "$root/DEBIAN/$script"
    [ -x "$root/DEBIAN/$script" ] || fail "$script can't be run"
done

# Settings in config.txt: each added once, kept off if turned off, and removed cleanly.
boot=$root/usr/share/zonk/boot-config.sh
[ -x "$boot" ] || fail "boot-config.sh can't be run"
config=$work/config.txt
printf 'dtparam=i2c_arm=on\n[pi5]\ndtoverlay=nospi10\n[all]\n' > "$config"
cp "$config" "$work/before.txt"
said=$("$boot" add "$config")
[ "$said" = "Restart the Pi once, so a servo can use the PWM socket." ] || fail "no word about restarting: $said"
said=$("$boot" add "$config")
[ -z "$said" ] || fail "adding again said: $said"
[ "$(grep -c '^gpio=5,6=pd$' "$config")" = 1 ] || fail "D5 isn't pulled down exactly once"
[ "$(grep -c '^dtoverlay=pwm,pin=12,func=4$' "$config")" = 1 ] || fail "the PWM isn't on exactly once"
[ "$(grep -c '^\[all\]$' "$config")" = 3 ] || fail "a setting might apply to one model only"
[ "$(tail -n 1 "$config")" = dtoverlay=pwm,pin=12,func=4 ] || fail "the PWM isn't last"
grep -qx 'dtoverlay=nospi10' "$config" || fail "a line was lost"
sed -i 's/^gpio=5,6=pd$/#gpio=5,6=pd/; s/^dtoverlay=pwm,pin=12,func=4$/#&/' "$config"
"$boot" add "$config" > /dev/null
! grep -q '^gpio=5,6=pd$' "$config" || fail "turning D5 quiet off didn't last"
! grep -q '^dtoverlay=pwm' "$config" || fail "turning the PWM off didn't last"
"$boot" remove "$config"
cmp -s "$config" "$work/before.txt" || fail "removing them changed other lines"
"$boot" remove "$config"
# A Pi that had only the D5 setting, from before the servo, gets the PWM too.
printf 'dtparam=i2c_arm=on\n\n[all]\n# Zonk: keeps socket D5 quiet while the Pi starts. To stop it, put # in front of the next line.\ngpio=5,6=pd\n' > "$config"
"$boot" add "$config" > /dev/null
[ "$(grep -c '^gpio=5,6=pd$' "$config")" = 1 ] || fail "an update added D5 twice"
grep -qx 'dtoverlay=pwm,pin=12,func=4' "$config" || fail "an update didn't add the PWM"
# Removing the package takes the lines out while the script that does it is still there. An update
# leaves them.
mkdir -p "$root/boot/firmware"
cp "$work/before.txt" "$root/boot/firmware/config.txt"
"$boot" add "$root/boot/firmware/config.txt" > /dev/null
DPKG_ROOT=$root "$root/DEBIAN/prerm" upgrade 1.2.4
grep -qx 'gpio=5,6=pd' "$root/boot/firmware/config.txt" || fail "an update took the lines out of config.txt"
DPKG_ROOT=$root "$root/DEBIAN/prerm" remove
cmp -s "$root/boot/firmware/config.txt" "$work/before.txt" || fail "removing the package left its lines in config.txt"
# A Pi with no config.txt can still remove the package.
rm "$root/boot/firmware/config.txt"
DPKG_ROOT=$root "$root/DEBIAN/prerm" remove
# What runs after the files are removed can't use one of them.
! grep -q '/usr/share/zonk' "$root/DEBIAN/postrm" || fail "postrm uses a file that is gone by then"
"$boot" add "$work/missing.txt"
[ ! -e "$work/missing.txt" ] || fail "a missing config.txt was made"
! "$boot" sideways "$config" 2>/dev/null || fail "a wrong action was accepted"

# systemd ignores settings it doesn't know, so a spelling mistake has to be caught here.
for unit in "$root"/usr/lib/systemd/system/*.service; do
    sed 's|/usr/bin/zonk|/bin/true|' "$unit" > "$work/$(basename "$unit")"
done
said=$(systemd-analyze verify --man=no "$work/zonk.service" "$work/zonk-name.service" \
    "$work/zonk-strip.service" 2>&1 | grep -F "$work" || true)
[ -z "$said" ] || fail "$said"

# Settings that can't be used end Zonk for good, and anything else that keeps ending it is started
# again more and more slowly, up to every 30 seconds. The crash guard's tests read these too.
unit=$root/usr/lib/systemd/system/zonk.service
for line in Restart=always RestartPreventExitStatus=78 RestartSec=1 RestartSteps=10 RestartMaxDelaySec=30 \
    StartLimitIntervalSec=0; do
    [ "$(grep -cx "$line" "$unit")" = 1 ] || fail "zonk.service doesn't have $line once"
done

# Every service in the package is turned on when it is installed, stopped when it is removed, and
# forgotten when it is purged.
services=$root/usr/share/zonk/services.sh
[ -x "$services" ] || fail "services.sh can't be run"
for unit in "$root"/usr/lib/systemd/system/*.service; do
    name=$(basename "$unit")
    grep '^services=' "$services" | grep -qw "$name" || fail "$name isn't turned on"
    grep 'deb-systemd-invoke stop' "$root/DEBIAN/prerm" | grep -qw "$name" || fail "$name isn't stopped"
    grep 'deb-systemd-helper purge' "$root/DEBIAN/postrm" | grep -qw "$name" || fail "$name isn't forgotten"
done

# A pretend systemctl, for a pretend Pi in $DPKG_ROOT. It writes in said.txt what it was asked to
# change. A service is turned on while it has a link where systemd keeps them, runs while it has a
# file in running/, and fails to start while it has one in broken/.
mkdir -p "$work/bin"
cat > "$work/bin/systemctl" << 'EOF'
#!/bin/sh
verb= units= quiet=no
for word; do
    case $word in
    --quiet) quiet=yes ;;
    -*) ;;
    *) if [ -z "$verb" ]; then verb=$word; else units="$units $word"; fi ;;
    esac
done
wants=$DPKG_ROOT/etc/systemd/system/multi-user.target.wants
case $verb in
is-active | is-enabled) ;;
*) echo "$verb$units" >> "$DPKG_ROOT/said.txt" ;;
esac
for unit in $units; do
    case $verb in
    is-active) [ -e "$DPKG_ROOT/running/$unit" ] || exit 3 ;;
    is-enabled)
        if [ -L "$wants/$unit" ]; then state=enabled; else state=disabled; fi
        [ "$quiet" = yes ] || echo "$state"
        [ "$state" = enabled ]
        ;;
    enable) mkdir -p "$wants" && ln -sf "/usr/lib/systemd/system/$unit" "$wants/$unit" ;;
    start | restart)
        rm -f "$DPKG_ROOT/running/$unit"
        [ ! -e "$DPKG_ROOT/broken/$unit" ] || exit 1
        touch "$DPKG_ROOT/running/$unit"
        ;;
    stop) rm -f "$DPKG_ROOT/running/$unit" ;;
    esac
done
EOF
chmod 755 "$work/bin/systemctl"
all="zonk-name.service zonk-strip.service zonk.service"
# A new pretend Pi, with the package's service files and nothing turned on or running.
new_pi() {
    pi=$work/$1
    mkdir -p "$pi/usr/lib/systemd/system" "$pi/running" "$pi/broken"
    cp "$root"/usr/lib/systemd/system/*.service "$pi/usr/lib/systemd/system/"
}
# As dpkg runs it, on the pretend Pi. Puts what it says in $said.
on_pi() {
    : > "$pi/said.txt"
    said=$(DPKG_ROOT=$pi DPKG_MAINTSCRIPT_PACKAGE=zonk PATH="$work/bin:$PATH" "$@" 2> /dev/null)
}
is_on() { [ -L "$pi/etc/systemd/system/multi-user.target.wants/$1" ]; }
is_running() { [ -e "$pi/running/$1" ]; }
# What a teacher does with sudo systemctl disable --now.
turn_off() {
    rm "$pi/etc/systemd/system/multi-user.target.wants/$1"
    rm -f "$pi/running/$1"
}
running_said="Zonk is running. On this Pi, open http://localhost in a web browser."

# A first install turns on all three and starts the helper, then Zonk.
new_pi first
on_pi "$services" enable ""
for unit in $all; do
    is_on "$unit" || fail "a first install didn't turn on $unit"
done
on_pi "$services" start
[ "$said" = "$running_said" ] || fail "a first install said: $said"
[ "$(cat "$pi/said.txt")" = "$(printf 'restart zonk-strip.service\nrestart zonk.service')" ] ||
    fail "a first install didn't start the helper, then Zonk: $(cat "$pi/said.txt")"

# An update leaves a service that was turned off and stopped as it is, and says so for Zonk.
for unit in zonk.service zonk-strip.service zonk-name.service; do
    new_pi "off-$unit"
    on_pi "$services" enable ""
    on_pi "$services" start
    turn_off "$unit"
    on_pi "$services" enable 1.2.2
    ! is_on "$unit" || fail "an update turned $unit back on"
    on_pi "$services" start
    ! is_running "$unit" || fail "an update started $unit, which was off"
    for other in $all; do
        [ "$other" = "$unit" ] || is_on "$other" || fail "turning $unit off turned $other off too"
    done
done
[ "$said" = "$running_said" ] || fail "an update with the name service off said: $said"
pi=$work/off-zonk.service
on_pi "$services" start
[ "$said" = "Zonk is turned off, so it was left off. To turn it on, run: sudo systemctl enable --now zonk" ] ||
    fail "an update with Zonk off said: $said"
[ "$(cat "$pi/said.txt")" = "restart zonk-strip.service" ] ||
    fail "an update with Zonk off didn't start just the helper: $(cat "$pi/said.txt")"

# An update with everything running starts the helper again, then Zonk.
new_pi update
on_pi "$services" enable ""
on_pi "$services" start
on_pi "$services" enable 1.2.2
on_pi "$services" start
[ "$said" = "$running_said" ] || fail "an update said: $said"
[ "$(cat "$pi/said.txt")" = "$(printf 'restart zonk-strip.service\nrestart zonk.service')" ] ||
    fail "an update didn't start the helper again, then Zonk: $(cat "$pi/said.txt")"
for unit in $all; do
    is_on "$unit" || fail "an update turned $unit off"
done
# Zonk is turned on but doesn't start.
touch "$pi/broken/zonk.service"
on_pi "$services" start
[ "$said" = "Zonk didn't start. To see why, run: sudo journalctl -u zonk" ] ||
    fail "Zonk failing to start said: $said"

# An update from a version that didn't have a service turns the new one on.
new_pi added
on_pi "$services" enable ""
turn_off zonk-strip.service
rm "$pi/var/lib/systemd/deb-systemd-helper-enabled/zonk-strip.service.dsh-also" \
    "$pi/var/lib/systemd/deb-systemd-helper-enabled/multi-user.target.wants/zonk-strip.service"
on_pi "$services" enable 1.2.2
is_on zonk-strip.service || fail "an update didn't turn on a new service"

# Versions from before services.sh didn't keep track of what they turned on. An update from one
# leaves each service it had as it is, and turns on the helper if it didn't have it: it came in 0.4.0.
new_pi untracked
for unit in zonk-name.service zonk.service; do
    mkdir -p "$pi/etc/systemd/system/multi-user.target.wants"
    ln -s "/usr/lib/systemd/system/$unit" "$pi/etc/systemd/system/multi-user.target.wants/$unit"
done
turn_off zonk.service
on_pi "$services" enable 0.3.0
! is_on zonk.service || fail "an update from 0.3.0 turned Zonk back on"
is_on zonk-name.service || fail "an update from 0.3.0 turned the name service off"
is_on zonk-strip.service || fail "an update from 0.3.0 didn't turn on the helper"
turn_off zonk-strip.service
on_pi "$services" enable 0.4.0
! is_on zonk-strip.service || fail "an update after 0.3.0 turned the helper back on"
new_pi untracked-0.4.0
mkdir -p "$pi/etc/systemd/system/multi-user.target.wants"
ln -s /usr/lib/systemd/system/zonk.service "$pi/etc/systemd/system/multi-user.target.wants/zonk.service"
on_pi "$services" enable 0.4.0
! is_on zonk-strip.service || fail "an update from 0.4.0 turned the helper back on"
is_on zonk.service || fail "an update from 0.4.0 turned Zonk off"

# Purging forgets what was turned off, so installing again turns everything on.
new_pi purged
on_pi "$services" enable ""
turn_off zonk.service
on_pi "$root/DEBIAN/postrm" purge
for unit in $all; do
    ! is_on "$unit" || fail "purging left $unit turned on"
done
[ ! -e "$pi/var/lib/systemd/deb-systemd-helper-enabled" ] || fail "purging left what was turned on"
on_pi "$services" enable ""
is_on zonk.service || fail "installing after purging left Zonk off"
! "$services" sideways 2> /dev/null || fail "services.sh accepted a wrong action"

# The Zonk service can reach the helper's socket: the helper's group is Zonk's own.
grep -qx 'Group=zonk' "$root/usr/lib/systemd/system/zonk-strip.service" ||
    fail "the zonk group can't reach the strip helper"
grep -qx 'RuntimeDirectoryMode=0750' "$root/usr/lib/systemd/system/zonk-strip.service" ||
    fail "the strip helper's folder isn't kept to its group"
grep -qx 'RuntimeDirectoryPreserve=restart' "$root/usr/lib/systemd/system/zonk-strip.service" ||
    fail "the strip helper's folder is lost when it restarts, so the PWM can't be put back"
# The teacher's folders for module files and pathways are made on the SD card.
for folder in modules pathways; do
    grep 'mkdir -p' "$root/DEBIAN/postinst" | grep -qw "/boot/firmware/zonk/$folder" ||
        fail "zonk/$folder isn't made on the SD card"
done

echo "The package is fine."
